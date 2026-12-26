//! The menu's window: input, drawing in step with the screen, and starting drives.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ruffle_core::PlayerEvent;
use ruffle_core::events::{MouseButton as Button, MouseWheelDelta};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

use crate::SIZE;
use crate::game::{Action, Game};
use crate::menu::Menu;

/// How often to look whether the drive has ended.
const DRIVE_CHECK: Duration = Duration::from_millis(200);

struct App {
    game: Rc<RefCell<Game>>,
    movies: PathBuf,
    open: Option<(Menu, Arc<Window>)>,
    /// In window pixels, and whether the movie still has to be told.
    mouse: (f64, f64),
    moved: bool,
    drive: Option<Child>,
    speed: Option<Speed>,
}

/// Counts frames, to print how many are drawn each second when `MENU_FPS` is set.
struct Speed {
    since: Instant,
    last: Instant,
    frames: u32,
    worst: Duration,
}

impl Speed {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            since: now,
            last: now,
            frames: 0,
            worst: Duration::ZERO,
        }
    }

    fn drawn(&mut self) {
        self.frames += 1;
        self.worst = self.worst.max(self.last.elapsed());
        self.last = Instant::now();
        if self.since.elapsed() >= Duration::from_secs(1) {
            let worst = self.worst.as_secs_f64() * 1000.0;
            println!("{} frames, longest gap {worst:.0} ms", self.frames);
            *self = Self::new();
        }
    }
}

/// Runs the menu until it is closed.
pub fn run(game: Rc<RefCell<Game>>, movies: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut app = App {
        game,
        movies: movies.to_owned(),
        open: None,
        mouse: (0.0, 0.0),
        moved: false,
        drive: None,
        speed: std::env::var_os("MENU_FPS").map(|_| Speed::new()),
    };
    EventLoop::new()?.run_app(&mut app)?;
    Ok(())
}

impl App {
    fn start(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn std::error::Error>> {
        let attributes = Window::default_attributes()
            .with_title("Train Simulator")
            .with_inner_size(winit::dpi::PhysicalSize::new(SIZE.0, SIZE.1));
        let window = Arc::new(event_loop.create_window(attributes)?);
        let menu = Menu::in_window(self.game.clone(), &self.movies, window.clone())?;
        self.open = Some((menu, window));
        Ok(())
    }

    /// Tells the movie where the mouse is. A mouse reports many times a frame, and each report
    /// has the movie look for what is under it, so only the last one is passed on.
    fn move_mouse(&mut self) {
        if let Some((menu, _)) = &self.open
            && std::mem::take(&mut self.moved)
        {
            let (x, y) = self.mouse;
            menu.send(PlayerEvent::MouseMove { x, y });
        }
    }

    /// Does what the movie asked for.
    fn act(&mut self, event_loop: &ActiveEventLoop) {
        let action = self.game.borrow_mut().action.take();
        match action {
            Some(Action::Quit) => event_loop.exit(),
            Some(Action::Play(arguments)) => {
                let viewer = crate::viewer();
                println!("{} {arguments:?}", viewer.display());
                match std::process::Command::new(&viewer).args(&arguments).spawn() {
                    Ok(child) => {
                        self.drive = Some(child);
                        if let Some((_, window)) = &self.open {
                            window.set_visible(false);
                        }
                    }
                    Err(error) => eprintln!("{}: {error}", viewer.display()),
                }
            }
            None => {}
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.open.is_none()
            && let Err(error) = self.start(event_loop)
        {
            eprintln!("cannot open a window: {error}");
            event_loop.exit();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if !matches!(event, WindowEvent::CursorMoved { .. }) {
            self.move_mouse();
        }
        let Some((menu, _)) = &mut self.open else {
            return;
        };
        let (x, y) = self.mouse;
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                menu.draw();
                if let Some(speed) = &mut self.speed {
                    speed.drawn();
                }
            }
            WindowEvent::Resized(size) => menu.resize(size.width, size.height),
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = (position.x, position.y);
                self.moved = true;
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => menu.send(match state {
                ElementState::Pressed => PlayerEvent::MouseDown {
                    x,
                    y,
                    button: Button::Left,
                    index: None,
                },
                ElementState::Released => PlayerEvent::MouseUp {
                    x,
                    y,
                    button: Button::Left,
                },
            }),
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                menu.key(&event.logical_key, event.text.as_deref());
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let delta = match delta {
                    MouseScrollDelta::LineDelta(_, y) => MouseWheelDelta::Lines(f64::from(y)),
                    MouseScrollDelta::PixelDelta(p) => MouseWheelDelta::Pixels(p.y),
                };
                menu.send(PlayerEvent::MouseWheel { delta });
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(drive) = &mut self.drive {
            if matches!(drive.try_wait(), Ok(None)) {
                event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + DRIVE_CHECK));
                return;
            }
            self.drive = None;
            if let Some((_, window)) = &self.open {
                window.set_visible(true);
                window.focus_window();
            }
        }
        self.move_mouse();
        let Some((menu, window)) = &mut self.open else {
            return;
        };
        let (redraw, wait) = menu.run();
        if redraw {
            window.request_redraw();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + wait));
        self.act(event_loop);
    }
}
