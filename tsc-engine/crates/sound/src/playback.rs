//! The thread that mixes and plays. The player takes the sound at the pace it is heard, so how long
//! the frames take does not matter to it.

use std::thread;
use std::time::Duration;

use crate::Player;
use crate::mixing::{Mixer, News};

/// Frames mixed at once: about 10 ms.
const FRAMES: usize = 512;
/// Milliseconds without an update until it goes silent: the window is hidden, or the program hangs.
const PATIENCE: u64 = 2000;

/// Mixes and plays until the other end of the mixer's link is gone. Without a way to play it, it is
/// mixed all the same, so that sounds come to their end.
pub(crate) fn start(mixer: Mixer, rate: u32) {
    let mix = move || {
        let mut player = Player::start(rate)
            .inspect_err(|error| eprintln!("sound: no way to play it ({error})"))
            .ok();
        run(mixer, rate, |block| {
            let Some(playing) = &mut player else {
                thread::sleep(duration(block.len() / 2, rate));
                return;
            };
            if let Err(error) = playing.write(block) {
                eprintln!("sound: the player stopped ({error})");
                player = None;
            }
        });
        if let Some(player) = player {
            let _ = player.finish();
        }
    };
    if let Err(error) = thread::Builder::new().name("sound".to_owned()).spawn(mix) {
        eprintln!("sound: no thread to play it ({error})");
    }
}

/// How long so many frames sound.
pub(crate) fn duration(frames: usize, rate: u32) -> Duration {
    Duration::from_secs_f64(frames as f64 / f64::from(rate))
}

/// Gives `play` one block after the other. It waits until there is room for more.
fn run(mut mixer: Mixer, rate: u32, mut play: impl FnMut(&[f32])) {
    let mut block = [0.0; 2 * FRAMES];
    let patience = PATIENCE * u64::from(rate) / 1000;
    let mut alone = 0;
    loop {
        let news = mixer.take_changes();
        match news {
            News::Update => alone = 0,
            News::None => alone += FRAMES as u64,
            News::End => alone = patience,
        }
        mixer.set_alone(alone >= patience);
        mixer.render(&mut block);
        play(&block);
        if news == News::End {
            return;
        }
    }
}

#[cfg(test)]
mod tests;
