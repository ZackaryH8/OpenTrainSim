//! One person: what they are doing, how they walk and which clip they play.

use glam::Vec2;

use crate::ground::Ground;
use crate::platform::Door;
use crate::random::Random;
use crate::steering::{Walker, Way};

/// Seconds to fade in or out.
const FADE: f32 = 0.3;
/// Slower than this, metres per second, a person stands.
const STANDING: f32 = 0.1;
/// Seconds from one clip to another.
pub(crate) const BLEND: f32 = 0.5;

/// Someone people are made from.
#[derive(Debug, Clone, PartialEq)]
pub struct Character {
    /// How often it is chosen, against the others.
    pub share: f32,
    /// Metres per second.
    pub walk_speed: f32,
    /// Spring, summer, autumn and winter.
    pub seasons: [bool; 4],
    pub in_dry: bool,
    pub in_rain: bool,
    /// Seconds each of its clips for standing about takes.
    pub waits: Vec<f32>,
}

/// What a person's model plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clip {
    /// One of those in [`Character::waits`].
    Wait(usize),
    Walk,
    Shuffle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Playing {
    pub clip: Clip,
    /// Seconds since it began. It goes round.
    pub time: f32,
    /// The clip before, how long that has played, and how much of this one is seen, 0 to 1.
    pub before: Option<(Clip, f32, f32)>,
}

/// What a person is doing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    /// Walking to where they will wait.
    Arriving,
    Waiting,
    /// Walking to a train's door.
    ToDoor(Door),
    /// Standing by it while others get off.
    AtDoor,
    /// Stepping in.
    Boarding(Door),
    /// Got off, and on the way out.
    Leaving,
    /// Fading away.
    Going,
    Gone,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    /// Which of the platform's characters it is.
    pub character: usize,
    pub state: State,
    /// How much of it is seen, 0 to 1.
    pub opacity: f32,
    pub playing: Playing,
    /// Which rows of its two palettes its clothes have their colours from, unless its character
    /// says.
    pub palettes: [u8; 2],
    pub(crate) walker: Walker,
    pub(crate) way: Way,
    /// Metres along the platform's line.
    at: f32,
    height: f32,
    /// The idle clip played when standing.
    idle: usize,
    /// Whether it went to a point of interest last time.
    pub(crate) amused: bool,
    /// It has settled what to do at the end of this round of its idle clip.
    settled: bool,
}

/// What a person wants of the platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wish {
    /// Another place to wait.
    Stroll,
    /// The nearest door of a train that loads, to walk to.
    Door,
    /// The same, to get in by.
    Board,
}

impl Person {
    pub(crate) fn new(
        character: usize,
        top_speed: f32,
        way: Way,
        state: State,
        ground: &Ground,
        palettes: [u8; 2],
    ) -> Self {
        let place = way.corners.first().copied().unwrap_or_default();
        let ahead = way
            .corners
            .iter()
            .find_map(|corner| (*corner - place).try_normalize());
        let beside = ground.nearest(place);
        Self {
            character,
            state,
            opacity: 0.0,
            playing: Playing {
                clip: Clip::Wait(0),
                time: 0.0,
                before: None,
            },
            palettes,
            walker: Walker {
                place,
                ahead: ahead.unwrap_or(beside.ahead),
                speed: 0.0,
                top_speed,
                pull: Vec2::ZERO,
            },
            way,
            at: beside.at,
            height: beside.height,
            idle: 0,
            amused: false,
            settled: false,
        }
    }

    pub fn place(&self) -> Vec2 {
        self.walker.place
    }

    /// Metres above the start of the platform's line.
    pub fn height(&self) -> f32 {
        self.height
    }

    /// Where it faces, a unit vector.
    pub fn ahead(&self) -> Vec2 {
        self.walker.ahead
    }

    /// Metres per second.
    pub fn speed(&self) -> f32 {
        self.walker.speed
    }

    /// Sends it along another way.
    pub(crate) fn send(&mut self, way: Way) {
        self.way = way;
        self.state = State::Arriving;
    }

    fn is_standing(&self) -> bool {
        matches!(
            self.state,
            State::Waiting | State::AtDoor | State::Going | State::Gone
        )
    }

    /// Moves it and its clip on. `others` are those it keeps clear of.
    pub(crate) fn walk(
        &mut self,
        seconds: f32,
        ground: &Ground,
        others: impl Iterator<Item = Walker>,
        character: Option<&Character>,
    ) {
        let change = seconds / FADE;
        self.opacity = match self.state {
            State::Going | State::Gone => (self.opacity - change).max(0.0),
            _ => (self.opacity + change).min(1.0),
        };
        if self.is_standing() {
            self.walker.brake(seconds);
        } else {
            let pull = self.pull(ground, others);
            self.walker.step(pull, seconds);
        }
        let beside = ground.beside(self.walker.place, self.at);
        (self.at, self.height) = (beside.at, beside.height);
        self.play(seconds, character);
    }

    /// Only the first thing that pulls counts.
    fn pull(&self, ground: &Ground, others: impl Iterator<Item = Walker>) -> Vec2 {
        let boarding = match self.state {
            State::Boarding(door) => Some(door.step()),
            _ => None,
        };
        let walker = &self.walker;
        let free = boarding.is_none() && !self.way.checked;
        let first = |pull: Vec2| (pull != Vec2::ZERO).then_some(pull);
        let kept = free.then(|| {
            first(walker.avoid_edges(ground)).or_else(|| first(walker.avoid_obstacles(ground)))
        });
        kept.flatten()
            .or_else(|| first(walker.avoid(others)))
            .unwrap_or_else(|| match boarding {
                Some(step) => walker.seek(step),
                None => first(walker.follow(&self.way)).unwrap_or_else(|| walker.walk_on()),
            })
    }

    fn play(&mut self, seconds: f32, character: Option<&Character>) {
        let speed = self.walker.speed;
        let wanted = if speed <= STANDING {
            Clip::Wait(self.idle)
        } else if speed >= self.walker.top_speed - 0.1 {
            Clip::Walk
        } else {
            Clip::Shuffle
        };
        let playing = &mut self.playing;
        playing.time += seconds;
        if let Some((_, time, share)) = &mut playing.before {
            *time += seconds;
            *share += seconds / BLEND;
            if *share >= 1.0 {
                playing.before = None;
            }
        }
        if wanted != playing.clip && playing.before.is_none() {
            let before = (playing.clip, playing.time, 0.0);
            *playing = Playing {
                clip: wanted,
                time: 0.0,
                before: Some(before),
            };
        }
        if let (Clip::Wait(clip), Some(character)) = (playing.clip, character)
            && let Some(&length) = character.waits.get(clip)
            && length > 0.0
        {
            playing.time %= length;
        }
    }

    /// Goes on to the next thing if it is time to. `loading` says that a train loads, and
    /// `clear` that nobody has to get off it any more.
    pub(crate) fn decide(
        &mut self,
        [loading, clear]: [bool; 2],
        character: Option<&Character>,
        random: &mut Random,
    ) -> Option<Wish> {
        /// Part of the idle clip after which it thinks of something else.
        const BORED: f32 = 0.9;
        /// How seldom that is another place.
        const STROLLS: f32 = 0.999;
        /// Metres from its door where a person stops for those getting off.
        const BY_DOOR: f32 = 3.0;
        /// Metres from the step within which a person is in.
        const IN: f32 = 1.5;
        let away = self.walker.place.distance(self.way.end());
        match self.state {
            State::Arriving if away < 4.0 * self.way.radius => {
                self.state = State::Waiting;
                self.settled = false;
            }
            State::Arriving | State::Waiting if loading => return Some(Wish::Door),
            State::Waiting => {
                let length = character.and_then(|one| one.waits.get(self.idle).copied());
                let part = length.map_or(0.0, |length| self.playing.time / length.max(0.01));
                if part <= BORED || !matches!(self.playing.clip, Clip::Wait(_)) {
                    self.settled = false;
                } else if !self.settled && random.part() > STROLLS {
                    self.settled = true;
                    return Some(Wish::Stroll);
                } else {
                    let clips = character.map_or(0, |one| one.waits.len());
                    self.idle = random.below(clips);
                }
            }
            State::ToDoor(_) if away < BY_DOOR + random.part() => self.state = State::AtDoor,
            State::AtDoor if clear => return Some(Wish::Board),
            State::Boarding(door) if self.walker.place.distance(door.step()) < IN => {
                self.state = State::Going;
            }
            State::Leaving if away < self.way.radius + random.part() => self.state = State::Going,
            State::Going if self.opacity <= 0.0 => self.state = State::Gone,
            _ => {}
        }
        None
    }
}
