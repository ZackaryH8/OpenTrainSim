//! The two ends of the mixing: a [`Link`] on the thread that decides what sounds, and the [`Mixer`],
//! which makes the sound and can be on another thread. They only send each other messages: the mixer
//! never waits, and neither takes nor gives back memory. What it is done with goes back over the link.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, TrySendError, sync_channel};

use crate::efx::Reverb;
use crate::mixer::{BLOCK, FADE, Limiter, Route, Voice};
use crate::reverb::{Four, ReverbUnit};
use crate::runtime::InstanceId;

/// Updates that can be on their way to the mixer.
const UPDATES: usize = 64;
/// Most sounds the mixer has at once, with those that are fading out.
const SOUNDS: usize = 1024;

/// A sound the mixer plays.
pub(crate) struct Playing {
    pub id: InstanceId,
    pub voice: Voice,
    pub route: Route,
    pub pitch: f32,
    /// Set once it has run out.
    pub ended: Arc<AtomicBool>,
}

/// What the mixer is told.
pub(crate) enum Change {
    /// The mixer takes it out. Each has a higher id than those before.
    Start(Option<Box<Playing>>),
    Aim {
        id: InstanceId,
        route: Route,
        pitch: f32,
    },
    /// See [`Voice::cut`].
    Cut(InstanceId),
    /// See [`Voice::stop_loop`].
    StopLoop(InstanceId),
    /// Another reverb or none. The mixer leaves the old one in its place.
    Room(Option<Box<ReverbUnit>>),
    Tune(Reverb),
    /// Of everything, 0 to 1.
    Volume(f32),
    /// Everything stays where it is, silent, or goes on.
    Hold(bool),
}

/// What the mixer gives back, so that its memory is freed elsewhere.
enum Spent {
    Sound(#[expect(dead_code, reason = "only to be dropped")] Box<Playing>),
    Changes(Vec<Change>),
}

/// The end that tells the mixer what to do.
pub(crate) struct Link {
    send: SyncSender<Vec<Change>>,
    spent: Receiver<Spent>,
    /// Not sent yet.
    changes: Vec<Change>,
    /// Empty lists to use again.
    spare: Vec<Vec<Change>>,
    /// The mixer did not have room for the last update.
    behind: bool,
    /// How many sounds the mixer has.
    sounds: usize,
}

/// A mixer and the link to it.
pub(crate) fn link(rate: u32) -> (Link, Mixer) {
    let (send, changes) = sync_channel(UPDATES);
    // Everything that can be on its way fits, so giving back never fails.
    let (give_back, spent) = sync_channel(UPDATES + SOUNDS + 1);
    let link = Link {
        send,
        spent,
        changes: Vec::new(),
        spare: Vec::new(),
        behind: false,
        sounds: 0,
    };
    let mixer = Mixer {
        rate: rate as f32,
        changes,
        spent: give_back,
        playing: Vec::with_capacity(SOUNDS),
        room: None,
        wet: [[0.0; 4]; BLOCK],
        limiter: Limiter::default(),
        volume: 1.0,
        held: false,
        alone: false,
        level: 1.0,
    };
    (link, mixer)
}

impl Link {
    /// Whether the mixer has room for another sound.
    pub(crate) fn has_room(&self) -> bool {
        self.sounds < SOUNDS
    }

    /// Notes a change for the next [`flush`](Self::flush).
    pub(crate) fn push(&mut self, change: Change) {
        if matches!(change, Change::Start(_)) {
            self.sounds += 1;
        }
        // While the mixer does not listen, only the last of a sound's settings is kept.
        if self.behind
            && let Change::Aim { id, .. } = change
        {
            let same = |old: &&mut Change| matches!(old, Change::Aim { id: of, .. } if *of == id);
            if let Some(old) = self.changes.iter_mut().find(same) {
                *old = change;
                return;
            }
        }
        self.changes.push(change);
    }

    /// Sends the changes, which the mixer takes in together. Sent even if there are none, as a sign
    /// of life.
    pub(crate) fn flush(&mut self) {
        while let Ok(spent) = self.spent.try_recv() {
            match spent {
                Spent::Sound(_) => self.sounds -= 1,
                Spent::Changes(mut changes) => {
                    changes.clear();
                    self.spare.push(changes);
                }
            }
        }
        let next = self.spare.pop().unwrap_or_default();
        let changes = std::mem::replace(&mut self.changes, next);
        self.behind = false;
        if let Err(TrySendError::Full(unsent) | TrySendError::Disconnected(unsent)) =
            self.send.try_send(changes)
        {
            self.spare
                .push(std::mem::replace(&mut self.changes, unsent));
            self.behind = true;
        }
    }
}

/// What [`Mixer::take_changes`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum News {
    None,
    Update,
    /// The other end is gone.
    End,
}

/// Makes the sound.
pub(crate) struct Mixer {
    rate: f32,
    changes: Receiver<Vec<Change>>,
    spent: SyncSender<Spent>,
    /// By id.
    #[expect(
        clippy::vec_box,
        reason = "the boxes come from and go back to the link"
    )]
    playing: Vec<Box<Playing>>,
    /// The reverb that sounds. It goes on when nothing is sent to it any more.
    room: Option<Box<ReverbUnit>>,
    wet: [Four; BLOCK],
    limiter: Limiter,
    volume: f32,
    held: bool,
    /// No updates come any more.
    alone: bool,
    /// How much is heard, 0 to 1: it falls when held and rises after.
    level: f32,
}

impl Mixer {
    /// Takes in all that was sent.
    pub(crate) fn take_changes(&mut self) -> News {
        let mut news = News::None;
        loop {
            match self.changes.try_recv() {
                Ok(mut changes) => {
                    changes.iter_mut().for_each(|change| self.apply(change));
                    let _ = self.spent.try_send(Spent::Changes(changes));
                    news = News::Update;
                }
                Err(TryRecvError::Empty) => return news,
                Err(TryRecvError::Disconnected) => return News::End,
            }
        }
    }

    fn find(&mut self, id: InstanceId) -> Option<&mut Playing> {
        let at = self.playing.binary_search_by_key(&id, |playing| playing.id);
        Some(&mut self.playing[at.ok()?])
    }

    fn apply(&mut self, change: &mut Change) {
        match change {
            // The link sends no more than there is room for.
            Change::Start(sound) => self.playing.extend(sound.take()),
            Change::Aim { id, route, pitch } => {
                if let Some(playing) = self.find(*id) {
                    (playing.route, playing.pitch) = (*route, *pitch);
                }
            }
            Change::Cut(id) => {
                if let Some(playing) = self.find(*id) {
                    playing.voice.cut();
                }
            }
            Change::StopLoop(id) => {
                if let Some(playing) = self.find(*id) {
                    playing.voice.stop_loop();
                }
            }
            Change::Room(room) => std::mem::swap(&mut self.room, room),
            Change::Tune(reverb) => {
                if let Some(room) = &mut self.room {
                    room.tune(reverb);
                }
            }
            Change::Volume(volume) => self.volume = *volume,
            Change::Hold(held) => self.held = *held,
        }
    }

    /// Whether updates have stopped coming: everything is held until they do again.
    pub(crate) fn set_alone(&mut self, alone: bool) {
        self.alone = alone;
    }

    /// Renders `out.len() / 2` frames of interleaved stereo and moves the sounds on.
    pub(crate) fn render(&mut self, out: &mut [f32]) {
        for block in out.chunks_mut(2 * BLOCK) {
            self.render_block(block);
        }
    }

    fn render_block(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        let held = self.held || self.alone;
        if held && self.level == 0.0 {
            return;
        }
        let wet = &mut self.wet[..out.len() / 2];
        wet.fill([0.0; 4]);
        for playing in &mut self.playing {
            let Playing { route, pitch, .. } = **playing;
            playing.voice.mix_fx(out, wet, &route, pitch, self.rate);
            if playing.voice.finished() {
                playing.ended.store(true, Ordering::Release);
            }
        }
        let gone = |playing: &mut Box<Playing>| {
            let voice = &playing.voice;
            voice.finished() && !voice.fading()
        };
        for playing in self.playing.extract_if(.., gone) {
            let _ = self.spent.try_send(Spent::Sound(playing));
        }
        if let Some(room) = &mut self.room {
            for (frame, sent) in out.as_chunks_mut::<2>().0.iter_mut().zip(wet) {
                let [left, right] = room.tick(*sent);
                frame[0] += left;
                frame[1] += right;
            }
        }
        self.limiter.process(out, self.rate);
        let step = if held { -1.0 } else { 1.0 } / (FADE * self.rate);
        for frame in out.as_chunks_mut::<2>().0 {
            self.level = (self.level + step).clamp(0.0, 1.0);
            frame[0] *= self.volume * self.level;
            frame[1] *= self.volume * self.level;
        }
    }
}

#[cfg(test)]
mod tests;
