//! Runs the menus without a window, from a list of steps in `MENU_SCRIPT`, for testing. Steps are
//! separated by `;`: `wait SECONDS`, `click X Y` (movie pixels, 1280 × 720),
//! `type WORD`, `shot FILE.png` and `times LABEL`, which prints how long the frames since the last
//! one took. A drive that is started is only
//! printed.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use ruffle_core::PlayerEvent;
use ruffle_core::events::MouseButton;

use crate::game::Action;
use crate::menu::{Image, Menu};

const FRAME: Duration = Duration::from_millis(16);

/// The script to run, if there is one.
pub fn text() -> Option<&'static str> {
    static SCRIPT: OnceLock<Option<String>> = OnceLock::new();
    SCRIPT
        .get_or_init(|| std::env::var("MENU_SCRIPT").ok())
        .as_deref()
}

/// Carries out the steps, stopping early if the movie starts a drive or quits.
pub fn run(app: &mut Menu, script: &str) -> Result<(), Box<dyn std::error::Error>> {
    for step in script.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let words: Vec<&str> = step.split_whitespace().collect();
        match words[..] {
            ["wait", seconds] => {
                advance(app, Duration::from_secs_f64(seconds.parse()?));
            }
            ["click", x, y] => {
                let (x, y) = (x.parse()?, y.parse()?);
                let button = MouseButton::Left;
                app.send(PlayerEvent::MouseMove { x, y });
                advance(app, FRAME * 3);
                app.send(PlayerEvent::MouseDown {
                    x,
                    y,
                    button,
                    index: None,
                });
                advance(app, FRAME * 3);
                app.send(PlayerEvent::MouseUp { x, y, button });
                advance(app, FRAME * 3);
            }
            ["type", text] => {
                for codepoint in text.chars() {
                    app.send(PlayerEvent::TextInput { codepoint });
                }
                advance(app, FRAME * 3);
            }
            ["shot", file] => match advance(app, FRAME) {
                Some(image) => image.save(file)?,
                None => return Err("nothing was drawn".into()),
            },
            ["times", label] => {
                for (part, times) in ["run", "draw"].iter().zip(&mut app.times) {
                    let mut taken = std::mem::take(times);
                    taken.sort();
                    let at = |share: usize| {
                        let time = taken.get((taken.len() * share / 100).min(taken.len() - 1));
                        time.map_or(0.0, |t| t.as_secs_f64() * 1000.0)
                    };
                    if !taken.is_empty() {
                        println!(
                            "{label} {part}: {} frames, median {:.1} ms, 95% {:.1}, worst {:.1}",
                            taken.len(),
                            at(50),
                            at(95),
                            at(100)
                        );
                    }
                }
            }
            _ => return Err(format!("unknown step `{step}`").into()),
        }
        // This is a test: say what would be started, and open nothing.
        match app.game.borrow_mut().action.take() {
            Some(Action::Play(arguments)) => println!("viewer {arguments:?}"),
            Some(Action::Quit) => break,
            None => {}
        }
    }
    Ok(())
}

/// Runs the movie in real time for `time` and returns the last frame.
fn advance(app: &mut Menu, time: Duration) -> Option<Image> {
    let end = Instant::now() + time;
    loop {
        let started = Instant::now();
        app.run();
        app.draw();
        if Instant::now() >= end {
            return app.picture();
        }
        std::thread::sleep(FRAME.saturating_sub(started.elapsed()));
    }
}
