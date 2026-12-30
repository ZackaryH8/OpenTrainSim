//! The window's own thread, and the game's, which gets from it what the player does.
//!
//! The window is never kept waiting: a Wayland compositor throws a program out that does not take
//! its events for a moment, and a mouse can send a thousand of them a second.

use std::panic::resume_unwind;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::{self, JoinHandle};

use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, PhysicalKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::window::WindowId;

use super::*;

/// What the window's thread tells the game's.
enum Told {
    Window(WindowEvent),
    /// The mouse went this far, wherever the pointer is.
    Mouse(f64, f64),
}

/// Tells the window's thread that the game's is at its end, however it ends.
struct Ended;

struct Notice(EventLoopProxy<Ended>);

impl Drop for Notice {
    fn drop(&mut self) {
        // Without the window there is nothing left to end.
        self.0.send_event(Ended).ok();
    }
}

/// The window and what it is drawn to with, made on the window's thread.
pub(super) struct Opening {
    pub window: Arc<Window>,
    pub instance: wgpu::Instance,
    pub surface: wgpu::Surface<'static>,
    pub cursors: Cursors,
}

struct Game {
    events: Sender<Told>,
    thread: JoinHandle<std::result::Result<(), String>>,
}

struct App<'a> {
    args: &'a Args,
    proxy: EventLoopProxy<Ended>,
    game: Option<Game>,
    /// Why the program had to stop.
    error: Option<Box<dyn std::error::Error>>,
}

pub fn run(args: &Args) -> Result<()> {
    let event_loop = EventLoop::with_user_event().build()?;
    let mut app = App {
        args,
        proxy: event_loop.create_proxy(),
        game: None,
        error: None,
    };
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

impl App<'_> {
    fn open(&self, event_loop: &ActiveEventLoop) -> Result<Game> {
        let attributes = Window::default_attributes()
            .with_title(program_name(self.args))
            .with_inner_size(winit::dpi::LogicalSize::new(1280, 720));
        let window = Arc::new(event_loop.create_window(attributes)?);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(event_loop.owned_display_handle()),
        ));
        let opening = Opening {
            surface: instance.create_surface(window.clone())?,
            instance,
            window,
            cursors: Cursors::load(&game_folder(self.args), event_loop),
        };
        let (events, told) = channel();
        let (args, notice) = (self.args.clone(), Notice(self.proxy.clone()));
        let thread = thread::Builder::new()
            .name("game".to_owned())
            // As much as the main thread has: scripts and blueprints nest deeply.
            .stack_size(8 << 20)
            .spawn(move || {
                let _notice = notice;
                play(&args, opening, &told).map_err(|error| error.to_string())
            })?;
        Ok(Game { events, thread })
    }

    fn tell(&self, told: Told) {
        if let Some(game) = &self.game {
            // It may have just ended, and then says so.
            game.events.send(told).ok();
        }
    }
}

impl ApplicationHandler<Ended> for App<'_> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.game.is_some() {
            return;
        }
        match self.open(event_loop) {
            Ok(game) => self.game = Some(game),
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        self.tell(Told::Window(event));
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta: (x, y) } = event {
            self.tell(Told::Mouse(x, y));
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, _: Ended) {
        event_loop.exit();
        let Some(game) = self.game.take() else { return };
        match game.thread.join() {
            Ok(ended) => self.error = ended.err().map(Into::into),
            Err(panic) => resume_unwind(panic),
        }
    }
}

/// Runs the game until the player leaves it.
fn play(args: &Args, opening: Opening, told: &Receiver<Told>) -> Result<()> {
    /// How often a still screen looks whether something has changed.
    const LOOK: Duration = Duration::from_millis(50);
    let mut view = View::new(args, opening)?;
    // The window says when it is time to draw, once for each time it is asked.
    let mut asked = false;
    loop {
        view.dirty |= view.ui.poll();
        // A screen that hides the drive only changes when something happens, so it is only
        // drawn then: the program sleeps in between.
        let draws = view.ui.shows_the_drive() || view.pending.is_some() || view.dirty;
        if draws && !asked {
            asked = true;
            view.window.request_redraw();
        }
        let first = match told.recv_timeout(LOOK) {
            Ok(first) => first,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        // Of the places the pointer went through meanwhile only the last counts, unless something
        // was done at one.
        let mut moved = None;
        for told in std::iter::once(first).chain(told.try_iter()) {
            let event = match told {
                Told::Mouse(x, y) => {
                    view.look(x, y);
                    continue;
                }
                Told::Window(event @ WindowEvent::CursorMoved { .. }) => {
                    moved = Some(event);
                    continue;
                }
                Told::Window(event) => event,
            };
            asked &= !matches!(event, WindowEvent::RedrawRequested);
            for event in moved.take().into_iter().chain([event]) {
                if view.event(event)? {
                    return Ok(());
                }
            }
        }
        if let Some(moved) = moved
            && view.event(moved)?
        {
            return Ok(());
        }
    }
}

impl View {
    fn look(&mut self, x: f64, y: f64) {
        if self.looking && !self.is_locked() {
            let fast = self.held().fast;
            self.rig.look(x as f32, y as f32, fast);
        }
    }

    /// Does what an event of the window asks for. Returns whether the program is to end.
    fn event(&mut self, event: WindowEvent) -> Result<bool> {
        if !matches!(event, WindowEvent::RedrawRequested) {
            self.dirty = true;
        }
        match event {
            WindowEvent::CloseRequested => return Ok(true),
            WindowEvent::Resized(size) => self.resize(size.width, size.height),
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else {
                    return Ok(false);
                };
                let key = layout_key(key, &event.key_without_modifiers());
                if event.state == ElementState::Pressed {
                    if key == KeyCode::KeyQ && self.held().ctrl {
                        return Ok(true);
                    }
                    if key == KeyCode::F11 {
                        self.ui.settings.fullscreen = !self.ui.settings.fullscreen;
                        self.ui.settings.save();
                        self.apply_settings();
                        return Ok(false);
                    }
                    if self.ui.screen != Screen::Closed {
                        if let Some(request) = self.ui.key(key, event.text.as_deref())
                            && self.obey(request)
                        {
                            return Ok(true);
                        }
                        return Ok(false);
                    }
                    if key == KeyCode::Escape {
                        self.open_ui(Screen::Pause);
                        return Ok(false);
                    }
                    if matches!(key, KeyCode::Enter | KeyCode::NumpadEnter)
                        && !event.repeat
                        && self
                            .content
                            .route_mut()
                            .is_some_and(|route| route.close_message())
                    {
                        return Ok(false);
                    }
                    if self.is_locked() {
                        return Ok(false);
                    }
                    if !event.repeat {
                        self.press(key);
                    }
                    if self.ui.screen != Screen::Closed {
                        return Ok(false);
                    }
                    self.keys.insert(key);
                } else {
                    // One that did nothing when it went down does nothing now.
                    if !self.keys.remove(&key) {
                        return Ok(false);
                    }
                    let modifiers = self.modifiers();
                    if let Some(arrow) = arrow(key) {
                        self.rig.release(arrow);
                    } else if camera_key(key, modifiers.shift, modifiers.control).is_none()
                        && let Some(drive) = self.content.drive_mut()
                    {
                        drive.key_up(key, modifiers);
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                // Wherever it comes up, also over the map or a menu.
                if button == MouseButton::Left && state == ElementState::Released {
                    self.release_hud();
                }
                if self.ui.screen == Screen::Closed && self.map_open() {
                    let pressed = state == ElementState::Pressed;
                    let message = pressed && self.click_message(button);
                    if !message {
                        self.click_map(button, pressed);
                    }
                } else if self.ui.screen == Screen::Closed {
                    let pressed = state == ElementState::Pressed;
                    // Messages are over the task list.
                    let message = pressed && self.click_message(button);
                    if !message && !self.is_locked() && !self.click_tasks(button, pressed) {
                        self.click(button, pressed);
                    }
                } else if button == MouseButton::Left
                    && state == ElementState::Pressed
                    && let Some(request) = self.ui.click()
                    && self.obey(request)
                {
                    return Ok(true);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = [position.x, position.y];
                self.ui.pointer(self.pointer);
                if let Some(tasks) = &mut self.tasks {
                    tasks.point(self.pointer);
                }
                if self.map_open() {
                    self.point_map();
                } else if self.ui.screen == Screen::Closed && !self.is_locked() {
                    self.point();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.tooltip = None;
                self.ui.pointer([-1.0; 2]);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // 120 units a notch, as the game gets them.
                let units = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines * 120.0,
                    MouseScrollDelta::PixelDelta(at) => at.y as f32,
                };
                if self.ui.screen != Screen::Closed {
                    self.ui.wheel(units / 120.0);
                } else if self.map_open() {
                    if let Some(map) = &mut self.map {
                        map.wheel(units);
                    }
                } else if self.on_tasks() {
                    if let Some(tasks) = &mut self.tasks {
                        tasks.wheel(units / 120.0);
                    }
                } else if !self.is_locked() {
                    self.rig.wheel(units);
                }
            }
            // A release can be missed (a key let go in another window, or by the compositor), so
            // the modifiers the system reports win over the keys seen.
            WindowEvent::ModifiersChanged(modifiers) => {
                let state = modifiers.state();
                if !state.shift_key() {
                    self.keys.remove(&KeyCode::ShiftLeft);
                    self.keys.remove(&KeyCode::ShiftRight);
                }
                if !state.control_key() {
                    self.keys.remove(&KeyCode::ControlLeft);
                    self.keys.remove(&KeyCode::ControlRight);
                }
            }
            // Releases are not reported to a window without focus.
            WindowEvent::Focused(false) => {
                self.drop_keys();
                self.looking = false;
                self.release_hud();
                self.release_cab();
            }
            WindowEvent::RedrawRequested => self.frame()?,
            _ => {}
        }
        Ok(false)
    }
}

/// The key as the keyboard's layout names it. Key maps name letters as printed on the key, so a
/// letter goes by what it types (Z on a German keyboard is where a US one has Y). Everything else,
/// and a layout without Latin letters, goes by where the key is.
fn layout_key(physical: KeyCode, typed: &Key) -> KeyCode {
    use KeyCode::*;
    const LETTERS: [KeyCode; 26] = [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO,
        KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    ];
    let Key::Character(text) = typed else {
        return physical;
    };
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphabetic() => {
            LETTERS[usize::from(c.to_ascii_lowercase() as u8 - b'a')]
        }
        _ => physical,
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    fn typed(physical: KeyCode, text: &str) -> KeyCode {
        layout_key(physical, &Key::Character(text.into()))
    }

    #[test]
    fn a_letter_key_is_the_letter_it_types() {
        assert_eq!(typed(KeyCode::KeyY, "z"), KeyCode::KeyZ);
        assert_eq!(typed(KeyCode::KeyZ, "y"), KeyCode::KeyY);
        assert_eq!(typed(KeyCode::Semicolon, "m"), KeyCode::KeyM);
    }

    #[test]
    fn other_keys_go_by_their_place() {
        assert_eq!(typed(KeyCode::Semicolon, "\u{f6}"), KeyCode::Semicolon);
        assert_eq!(typed(KeyCode::Digit1, "1"), KeyCode::Digit1);
        assert_eq!(typed(KeyCode::KeyA, "\u{444}"), KeyCode::KeyA);
    }
}
