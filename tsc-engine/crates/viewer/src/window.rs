//! The window and its event loop: input, the frame, and the screens around a drive.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use render::{Antialiasing, Camera, Overlay, Renderer, most_samples};
use winit::application::ApplicationHandler;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Cursor, CursorIcon, CustomCursor, Fullscreen, Window, WindowId};

use crate::args::Args;
use crate::camera::{Arrow, Held, Rig, View as Seen, base_fov};
use crate::cursor;
use crate::dash;
use crate::fleet;
use crate::hud::{Hud, Mode, Viewpoint};
use crate::loader::{Content, Result, open_gpu, start_rig};
use crate::panel::Panel;
use crate::route::{CouplingPick, RouteView};
use crate::route_map::RouteMap;
use crate::task_list::TaskList;
use crate::ui::settings::Settings;
use crate::ui::{From, Request, Screen, Start, Ui};

mod couplings;
mod hud;
mod lock;
mod map;
mod task_list;

pub fn run(args: &Args) -> Result<()> {
    let event_loop = EventLoop::new()?;
    let mut app = App {
        args,
        view: None,
        error: None,
    };
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

/// Runs the program afresh, without the command line, which may name the old game folder.
fn restart() -> std::io::Result<()> {
    std::process::Command::new(std::env::current_exe()?)
        .env_remove("RAILWORKS_DIR")
        .spawn()
        .map(drop)
}

struct App<'a> {
    args: &'a Args,
    view: Option<View>,
    /// Why the program had to stop.
    error: Option<Box<dyn std::error::Error>>,
}

struct View {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    overlay: Overlay,
    /// Only on a route.
    hud: Option<Hud>,
    /// The route map, once it has been opened.
    map: Option<RouteMap>,
    /// The task list, once it has been opened.
    tasks: Option<TaskList>,
    ui: Ui,
    /// What the command line said, for opening another route.
    args: Args,
    /// The drive to start once the loading screen is on the window.
    pending: Option<Box<Start>>,
    /// Something happened that a still screen has to show.
    dirty: bool,
    content: Content,
    camera: Camera,
    /// The size of the screen at the start, which the field of view goes by.
    screen: (u32, u32),
    /// The cameras of the game, one of which is in use.
    rig: Rig,
    keys: HashSet<KeyCode>,
    looking: bool,
    /// What the mouse holds of the HUD.
    hud_held: Option<hud::Held>,
    /// Where the pointer is in the window, pixels from the top left.
    pointer: [f64; 2],
    /// What the pointer is over in the cab.
    tooltip: Option<String>,
    cursors: Cursors,
    /// Seconds until the title shows the speed again.
    title_wait: f64,
    last_frame: Instant,
    /// Seconds, for animated textures.
    time: f64,
    frames: FrameCounter,
    panel: Option<Panel>,
    name: String,
    /// Frames per second, smoothed.
    fps: f64,
    /// Seconds until the panel gets a new reading.
    panel_wait: f64,
    debug: bool,
}

impl ApplicationHandler for App<'_> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.view.is_some() {
            return;
        }
        match View::new(self.args, event_loop) {
            Ok(view) => self.view = Some(view),
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(view) = &mut self.view else { return };
        if !matches!(event, WindowEvent::RedrawRequested) {
            view.dirty = true;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => view.resize(size.width, size.height),
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else {
                    return;
                };
                if event.state == ElementState::Pressed {
                    if key == KeyCode::KeyQ && view.held().ctrl {
                        event_loop.exit();
                        return;
                    }
                    if key == KeyCode::F11 {
                        view.ui.settings.fullscreen = !view.ui.settings.fullscreen;
                        view.ui.settings.save();
                        view.apply_settings();
                        return;
                    }
                    if view.ui.screen != Screen::Closed {
                        if let Some(request) = view.ui.key(key, event.text.as_deref())
                            && view.obey(request)
                        {
                            event_loop.exit();
                        }
                        return;
                    }
                    if key == KeyCode::Escape {
                        view.open_ui(Screen::Pause);
                        return;
                    }
                    if matches!(key, KeyCode::Enter | KeyCode::NumpadEnter)
                        && !event.repeat
                        && view
                            .content
                            .route_mut()
                            .is_some_and(|route| route.close_message())
                    {
                        return;
                    }
                    if view.is_locked() {
                        return;
                    }
                    if !event.repeat {
                        view.press(key);
                    }
                    if view.ui.screen != Screen::Closed {
                        return;
                    }
                    view.keys.insert(key);
                } else {
                    // One that did nothing when it went down does nothing now.
                    if !view.keys.remove(&key) {
                        return;
                    }
                    let modifiers = view.modifiers();
                    if let Some(arrow) = arrow(key) {
                        view.rig.release(arrow);
                    } else if camera_key(key, false).is_none()
                        && let Some(drive) = view.content.drive_mut()
                    {
                        drive.key_up(key, modifiers);
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                // Wherever it comes up, also over the map or a menu.
                if button == MouseButton::Left && state == ElementState::Released {
                    view.release_hud();
                }
                if view.ui.screen == Screen::Closed && view.map_open() {
                    let pressed = state == ElementState::Pressed;
                    let message = pressed && view.click_message(button);
                    if !message {
                        view.click_map(button, pressed);
                    }
                } else if view.ui.screen == Screen::Closed {
                    let pressed = state == ElementState::Pressed;
                    // Messages are over the task list.
                    let message = pressed && view.click_message(button);
                    if !message && !view.is_locked() && !view.click_tasks(button, pressed) {
                        view.click(button, pressed);
                    }
                } else if button == MouseButton::Left
                    && state == ElementState::Pressed
                    && let Some(request) = view.ui.click()
                    && view.obey(request)
                {
                    event_loop.exit();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                view.pointer = [position.x, position.y];
                view.ui.pointer(view.pointer);
                if let Some(tasks) = &mut view.tasks {
                    tasks.point(view.pointer);
                }
                if view.map_open() {
                    view.point_map();
                } else if view.ui.screen == Screen::Closed && !view.is_locked() {
                    view.point();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                view.tooltip = None;
                view.ui.pointer([-1.0; 2]);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // 120 units a notch, as the game gets them.
                let units = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines * 120.0,
                    MouseScrollDelta::PixelDelta(at) => at.y as f32,
                };
                if view.ui.screen != Screen::Closed {
                    view.ui.wheel(units / 120.0);
                } else if view.map_open() {
                    if let Some(map) = &mut view.map {
                        map.wheel(units);
                    }
                } else if view.on_tasks() {
                    if let Some(tasks) = &mut view.tasks {
                        tasks.wheel(units / 120.0);
                    }
                } else if !view.is_locked() {
                    view.rig.wheel(units);
                }
            }
            // A release can be missed (a key let go in another window, or by the compositor), so
            // the modifiers the system reports win over the keys seen.
            WindowEvent::ModifiersChanged(modifiers) => {
                let state = modifiers.state();
                if !state.shift_key() {
                    view.keys.remove(&KeyCode::ShiftLeft);
                    view.keys.remove(&KeyCode::ShiftRight);
                }
                if !state.control_key() {
                    view.keys.remove(&KeyCode::ControlLeft);
                    view.keys.remove(&KeyCode::ControlRight);
                }
            }
            // Releases are not reported to a window without focus.
            WindowEvent::Focused(false) => {
                view.drop_keys();
                view.looking = false;
                view.release_hud();
                view.release_cab();
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) = view.frame() {
                    self.error = Some(error);
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (Some(view), DeviceEvent::MouseMotion { delta: (x, y) }) = (&mut self.view, event)
            && view.looking
            && !view.is_locked()
        {
            let fast = view.held().fast;
            view.rig.look(x as f32, y as f32, fast);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(view) = &mut self.view else { return };
        view.dirty |= view.ui.poll();
        // A screen that hides the drive only changes when something happens, so it is only
        // drawn then: the program sleeps in between.
        if view.ui.shows_the_drive() || view.pending.is_some() || view.dirty {
            event_loop.set_control_flow(ControlFlow::Poll);
            view.window.request_redraw();
        } else {
            let soon = Instant::now() + Duration::from_millis(50);
            event_loop.set_control_flow(ControlFlow::WaitUntil(soon));
        }
    }
}

impl View {
    fn new(args: &Args, event_loop: &ActiveEventLoop) -> Result<Self> {
        let mut name = args
            .path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if name.is_empty() {
            "OpenTrainSim".clone_into(&mut name);
        }
        let mut settings = Settings::load();
        if args.hud_given {
            settings.hud = args.hud;
        }
        if args.set_fov.is_some() {
            settings.fov = args.set_fov;
        }
        if let Some(level) = args.antialiasing {
            settings.antialiasing = level;
        }
        if args.distance_given {
            settings.distance = (args.distance / 1000.0).round().max(1.0) as u32;
        }
        let mut args = args.clone();
        args.distance = if args.distance_given {
            args.distance
        } else {
            f64::from(settings.distance) * 1000.0
        };
        let attributes = Window::default_attributes()
            .with_title(&name)
            .with_inner_size(winit::dpi::LogicalSize::new(1280, 720));
        let window = Arc::new(event_loop.create_window(attributes)?);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(event_loop.owned_display_handle()),
        ));
        let surface = instance.create_surface(window.clone())?;
        let (adapter, device, queue) = pollster::block_on(open_gpu(&instance, Some(&surface)))?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("the GPU cannot draw to this window")?;
        // Colours are written as they are, so an sRGB surface would brighten them.
        if let Some(format) = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(|f| *f == f.remove_srgb_suffix())
        {
            config.format = format;
        }
        config.present_mode = present_mode(settings.vsync);
        surface.configure(&device, &config);
        if settings.fullscreen {
            window.set_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        let samples = most_samples(&adapter, &device, config.format);
        let mut renderer = Renderer::new(device, queue, config.format, samples);
        crate::route::load_named_shaders(&mut renderer, &world::install_dir());
        renderer.set_antialiasing(Antialiasing::of_level(settings.antialiasing));
        let (mut content, camera) = Content::load(&args, &mut renderer)?;
        // From the screen at the start only, as in the game: a window resized later keeps it.
        let screen = window
            .current_monitor()
            .filter(|_| settings.fullscreen)
            .map_or(size, |monitor| monitor.size());
        let screen = (screen.width, screen.height);
        let base_fov = base_fov(settings.fov, screen);
        let mut rig = start_rig(&args, camera, base_fov);
        let camera = content.camera(&mut rig, 0.0, Held::default());
        let mut overlay = Overlay::new(&renderer);
        let hud = content
            .route_mut()
            .map(|route| Hud::load(route.game_folder(), &mut overlay, &renderer));
        let game = content
            .route_mut()
            .map_or_else(world::install_dir, |route| route.game_folder().to_owned());
        let cursors = Cursors::load(Some(&game), event_loop);
        let mut ui = Ui::new(&game, settings);
        ui.update.start();
        // Without a train chosen on the command line, ask.
        let ask = args.loco.is_none()
            && args.consist.is_none()
            && args.scenario.is_none()
            && matches!(content, Content::Empty | Content::Route(_));
        if !world::is_game_dir(&game) && args.path.as_os_str().is_empty() {
            ui.ask_folder(true);
        } else if ask {
            if content.route_mut().is_some() {
                ui.show_route(&std::path::absolute(&args.path)?);
            }
            ui.open(Screen::Setup);
        }
        ui.driving = content.drive_mut().is_some();
        Ok(Self {
            cursors,
            pointer: [0.0; 2],
            tooltip: None,
            window,
            surface,
            config,
            renderer,
            overlay,
            hud,
            map: None,
            tasks: None,
            ui,
            pending: None,
            dirty: true,
            content,
            camera,
            screen,
            rig,
            keys: HashSet::new(),
            looking: false,
            hud_held: None,
            title_wait: 0.0,
            last_frame: Instant::now(),
            time: args.time,
            frames: FrameCounter::new(),
            panel: Panel::start(args.panel),
            name,
            args,
            fps: 0.0,
            panel_wait: 0.0,
            debug: false,
        })
    }

    fn open_ui(&mut self, screen: Screen) {
        self.drop_keys();
        self.looking = false;
        self.release_hud();
        self.release_cab();
        self.tooltip = None;
        self.cursors.show(&self.window, Shape::Arrow);
        self.ui.driving = self.content.drive_mut().is_some();
        self.ui.open(screen);
    }

    /// Does what the interface asked. True if the program should end.
    fn obey(&mut self, request: Request) -> bool {
        match request {
            Request::Quit => return true,
            Request::Resume => {
                self.ui.open(Screen::Closed);
                self.drop_keys();
            }
            Request::Save => {
                self.save();
                return self.obey(Request::Resume);
            }
            Request::Apply => self.apply_settings(),
            Request::Drive(start) => self.pending = Some(start),
            Request::Browse => {
                let picked = rfd::FileDialog::new()
                    .set_title("Train Simulator Classic's RailWorks folder")
                    .set_parent(&*self.window)
                    .pick_folder();
                if let Some(folder) = picked
                    && let Some(request) = self.ui.folder_picked(&folder)
                {
                    return self.obey(request);
                }
            }
            // Too much has been read from the old folder to change it in place.
            Request::Restart => match restart() {
                Ok(()) => return true,
                Err(error) => eprintln!("cannot start again: {error}"),
            },
            // The same command line and environment: only the program is newer.
            Request::Relaunch(program) => match std::process::Command::new(program)
                .args(std::env::args_os().skip(1))
                .spawn()
            {
                Ok(_) => return true,
                Err(error) => eprintln!("cannot start the update: {error}"),
            },
        }
        false
    }

    fn apply_settings(&mut self) {
        let settings = &self.ui.settings;
        let mode = present_mode(settings.vsync);
        if self.config.present_mode != mode {
            self.config.present_mode = mode;
            self.surface.configure(self.renderer.device(), &self.config);
        }
        self.window
            .set_fullscreen(settings.fullscreen.then_some(Fullscreen::Borderless(None)));
        self.renderer
            .set_antialiasing(Antialiasing::of_level(settings.antialiasing));
        self.args.distance = f64::from(settings.distance) * 1000.0;
        let base_fov = base_fov(settings.fov, self.screen);
        // The paused picture changes at once too.
        self.camera.fov *= base_fov / self.rig.base_fov();
        self.rig.set_base_fov(base_fov);
        let exit_on_spad = self.ui.settings.exit_on_spad;
        let volumes = self.ui.settings.volumes();
        let coupling = self.ui.settings.coupling();
        if let Some(route) = self.content.route_mut() {
            route.set_distance(self.args.distance);
            route.set_exit_on_spad(exit_on_spad);
            route.set_coupling(coupling);
            route.set_volumes(volumes);
        }
        self.dirty = true;
    }

    /// Loads the route if it is not the one shown, and puts the train on it.
    fn start(&mut self, start: &Start) -> Result<()> {
        let same = self.content.route_mut().is_some()
            && std::path::absolute(&self.args.path)? == start.route;
        if !same {
            let mut args = self.args.clone();
            args.path.clone_from(&start.route);
            args.train = None;
            args.loco = None;
            let mut route = RouteView::open(&args, &mut self.renderer)?;
            let hud = Hud::load(route.game_folder(), &mut self.overlay, &self.renderer);
            self.map = None;
            // The old route goes only once the new one has opened.
            route.set_distance(args.distance);
            self.content = Content::Route(Box::new(route));
            self.hud.get_or_insert(hud);
            self.args = args;
        }
        let Some(route) = self.content.route_mut() else {
            return Ok(());
        };
        route.set_exit_on_spad(self.ui.settings.exit_on_spad);
        route.set_coupling(self.ui.settings.coupling());
        route.set_volumes(self.ui.settings.volumes());
        // They show the drive before.
        self.map = None;
        self.tasks = None;
        if !matches!(start.from, From::Saved) {
            route.start_scenario(&start.scenario, start.season, None)?;
            if let Some(seconds) = start.time {
                route.set_time_of_day(seconds);
            }
        }
        match &start.from {
            From::Spawn { spawn, train } => {
                let train = fleet::open(route.library(), train)?;
                route.spawn(&mut self.renderer, &train, spawn, 0.0)?;
            }
            From::Placed => route.drive_placed(&mut self.renderer, 0.0)?,
            From::Saved => route.resume(&mut self.renderer, &start.scenario)?,
        }
        // In the driver's seat. A train with no cab is seen from outside.
        self.rig = Rig::new(self.camera, self.rig.base_fov());
        self.rig.select(Seen::Front);
        self.rig.select(Seen::Cab);
        self.camera = self.content.camera(&mut self.rig, 0.0, Held::default());
        // Everything round the train is loaded before the loading screen goes.
        self.content.update(&mut self.renderer, &self.camera, true);
        Ok(())
    }

    /// Saves the drive, if there is one that can be.
    fn save(&mut self) {
        if let Some(route) = self.content.route_mut()
            && let Err(error) = route.save(&mut self.rig)
        {
            eprintln!("not saved: {error}");
        }
    }

    /// Whether the mouse works the cab: the view is from the driver's seat of a driven train.
    fn works_cab(&self) -> bool {
        self.rig.view() == Seen::Cab && self.ui.screen == Screen::Closed
    }

    /// The pointer as shares of the window, 0 to 1 from the left and from the bottom, and the
    /// window's width over its height.
    fn pointer_at(&self) -> ([f32; 2], f32) {
        let (width, height) = (f64::from(self.config.width), f64::from(self.config.height));
        let [x, y] = self.pointer;
        (
            [(x / width) as f32, (1.0 - y / height) as f32],
            (width / height) as f32,
        )
    }

    /// Whether a click closed the message shown.
    fn click_message(&mut self, button: MouseButton) -> bool {
        let at = [self.pointer[0] as f32, self.pointer[1] as f32];
        let route = self.content.route_mut();
        button == MouseButton::Left && route.is_some_and(|route| route.click_message(at))
    }

    fn click(&mut self, button: MouseButton, pressed: bool) {
        if button == MouseButton::Left {
            if !pressed {
                self.release_cab();
            } else if (!self.looking && self.press_hud()) || self.click_coupling() {
                return;
            } else if !self.looking && self.works_cab() {
                let (at, aspect) = self.pointer_at();
                let node = self.content.cab_node(&self.camera, at, aspect);
                if let Some(drive) = self.content.drive_mut()
                    && drive.cab_press(node.as_deref(), at)
                {
                    let shape = if drive.cab_grabbed() {
                        Shape::Closed
                    } else {
                        Shape::Arrow
                    };
                    self.tooltip = None;
                    self.cursors.show(&self.window, shape);
                    return;
                }
            }
        }
        // The right button turns the view while it is held.
        if button == MouseButton::Right {
            self.looking = pressed;
            if pressed {
                self.tooltip = None;
                self.cursors.show(&self.window, Shape::Arrow);
            }
        }
    }

    /// The pointer has moved: drags what is held, or says what it is over.
    fn point(&mut self) {
        if self.looking {
            return;
        }
        let cab_held = self
            .content
            .drive_mut()
            .is_some_and(|drive| drive.cab_grabbed());
        // The task list lies over the HUD.
        if !cab_held && (self.hud_held.is_some() || !self.on_tasks()) && self.point_hud() {
            return;
        }
        if !self.works_cab() {
            let shape = match self.coupling_at() {
                Some(CouplingPick::Couple) => Shape::Couple,
                Some(CouplingPick::Uncouple(_)) => Shape::Uncouple,
                None => Shape::Arrow,
            };
            self.cursors.show(&self.window, shape);
            return;
        }
        let held = self
            .content
            .drive_mut()
            .is_some_and(|drive| drive.cab_grabbed());
        // What is behind the task list is out of reach, but a lever held stays in hand.
        if !held && self.on_tasks() {
            self.tooltip = None;
            self.cursors.show(&self.window, Shape::Arrow);
            return;
        }
        let (at, aspect) = self.pointer_at();
        if held {
            if let Some(drive) = self.content.drive_mut() {
                drive.cab_drag(at);
            }
            return;
        }
        let node = self.content.cab_node(&self.camera, at, aspect);
        self.tooltip = node.and_then(|node| {
            let drive = self.content.drive_mut()?;
            drive.cab_hover(&node).map(str::to_owned)
        });
        let shape = if self.tooltip.is_some() {
            Shape::Open
        } else {
            Shape::Arrow
        };
        self.cursors.show(&self.window, shape);
    }

    /// Lets go of whatever the mouse holds in the cab.
    fn release_cab(&mut self) {
        if let Some(drive) = self.content.drive_mut()
            && drive.cab_grabbed()
        {
            drive.cab_release();
            self.cursors.show(&self.window, Shape::Arrow);
        }
    }

    /// A key goes down.
    fn press(&mut self, key: KeyCode) {
        match key {
            KeyCode::Digit9 => return self.toggle_map(),
            KeyCode::F1 => return self.toggle_tasks(),
            // The game's key too.
            KeyCode::F2 => return self.save(),
            // The HUD's key only closes the map while that is open.
            KeyCode::F5 if self.map_open() => return self.close_map(),
            KeyCode::F3 | KeyCode::F4 => {
                let wanted = if key == KeyCode::F3 {
                    Mode::Minimal
                } else {
                    Mode::Full
                };
                self.ui.settings.hud = self.ui.settings.hud.toggle(wanted);
                self.ui.settings.save();
            }
            // The game's engine information, shown with the HUD off.
            KeyCode::F5 => self.debug = !self.debug,
            _ => {}
        }
        if let Some(arrow) = arrow(key) {
            self.rig.press(arrow, self.held().ctrl);
            return;
        }
        if let Some(view) = camera_key(key, self.held().fast) {
            self.rig.select(view);
            return;
        }
        // The game's keys for asking to pass a signal at danger: ahead, or with Control behind
        // (`PassAtDangerAhead`, `PassAtDangerBehind`).
        if key == KeyCode::Tab {
            let behind = self.held().ctrl;
            if let Some(route) = self.content.route_mut() {
                route.request_pass(behind);
            }
            return;
        }
        // The game's door key.
        if key == KeyCode::KeyT
            && !self.held().ctrl
            && !self.held().fast
            && let Some(route) = self.content.route_mut()
        {
            route.toggle_doors();
        }
        // The game's key to couple by hand (`ManualCouple`).
        if key == KeyCode::KeyC && self.held().ctrl && self.held().fast {
            if let Some(route) = self.content.route_mut()
                && let Some(said) = route.couple()
            {
                println!("{said}");
            }
            return;
        }
        // The game's keys for the points ahead and behind.
        if key == KeyCode::KeyG && !self.held().ctrl {
            let behind = self.held().fast;
            if let Some(route) = self.content.route_mut()
                && let Some(said) = route.throw_points(behind)
            {
                println!("{said}");
            }
            return;
        }
        let modifiers = self.modifiers();
        if let Some(drive) = self.content.drive_mut() {
            drive.key(key, modifiers);
        }
    }

    /// The keys held that move the camera.
    /// The modifier keys held now, as the input mappers know them.
    fn modifiers(&self) -> world::Modifiers {
        let held = self.held();
        world::Modifiers {
            shift: held.fast,
            control: held.ctrl,
        }
    }

    fn held(&self) -> Held {
        let held = |key| self.keys.contains(&key);
        Held {
            up: held(KeyCode::ArrowUp),
            down: held(KeyCode::ArrowDown),
            left: held(KeyCode::ArrowLeft),
            right: held(KeyCode::ArrowRight),
            fast: held(KeyCode::ShiftLeft) || held(KeyCode::ShiftRight),
            ctrl: held(KeyCode::ControlLeft) || held(KeyCode::ControlRight),
        }
    }

    /// Forgets the keys held, whose releases may not be seen.
    fn drop_keys(&mut self) {
        self.keys.clear();
        self.rig.release(Arrow::Up);
        self.rig.release(Arrow::Down);
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            (self.config.width, self.config.height) = (width, height);
            self.surface.configure(self.renderer.device(), &self.config);
        }
    }

    fn frame(&mut self) -> Result<()> {
        let now = Instant::now();
        // Capped so that a pause does not throw the camera far away.
        let seconds = (now - self.last_frame).as_secs_f64().min(0.1);
        self.last_frame = now;
        // The interface pauses the drive.
        if self.ui.screen == Screen::Closed {
            self.run(seconds);
            self.run_map(seconds);
        }
        self.run_tasks(seconds);
        let shows_the_drive = self.ui.shows_the_drive();
        if shows_the_drive {
            self.content.update(&mut self.renderer, &self.camera, false);
        }
        self.tell_panel(seconds);

        use wgpu::CurrentSurfaceTexture as Current;
        let target = match self.surface.get_current_texture() {
            Current::Success(target) | Current::Suboptimal(target) => target,
            Current::Outdated => {
                self.surface.configure(self.renderer.device(), &self.config);
                return Ok(());
            }
            Current::Timeout | Current::Occluded => return Ok(()),
            other => return Err(format!("cannot draw to the window: {other:?}").into()),
        };
        let view = target.texture.create_view(&Default::default());
        let size = (self.config.width, self.config.height);
        // The map covers all of it.
        if shows_the_drive && !self.map_open() {
            self.content
                .draw(&mut self.renderer, &view, size, &self.camera, self.time);
        }
        self.overlay.clear();
        let map_open = self.map_open();
        if shows_the_drive && map_open {
            self.draw_map();
        } else if shows_the_drive
            && self.ui.settings.hud != Mode::Off
            && let Some(situation) = self.content.situation()
        {
            let view_point = Viewpoint::of(self.rig.view());
            // Paused, the HUD would only show through the menu.
            if self.ui.screen == Screen::Closed {
                match &self.hud {
                    Some(hud) if self.ui.settings.classic_hud => hud.draw(
                        &mut self.overlay,
                        size,
                        self.ui.settings.hud,
                        view_point,
                        &situation,
                    ),
                    _ => dash::draw(
                        &mut self.overlay,
                        size,
                        Ui::hud_scale(size.1),
                        self.ui.settings.hud,
                        &situation,
                    ),
                }
            }
        }
        let hud_shown = self.ui.settings.hud != Mode::Off && !map_open;
        self.draw_tasks();
        let beside = self.beside_tasks();
        if self.ui.screen == Screen::Closed
            && let Some(route) = self.content.route_mut()
        {
            route.draw_scenario(&mut self.overlay, &self.renderer, size, hud_shown, beside);
        }
        if self.debug
            && !map_open
            && self.ui.screen == Screen::Closed
            && self.ui.settings.hud == Mode::Off
            && let Some(lines) = self.content.debug_lines()
        {
            let width = 430.0;
            let height = 24.0 + lines.len() as f32 * 18.0;
            self.overlay
                .rect(12.0, 12.0, width, height, [0.02, 0.03, 0.04, 0.88]);
            for (index, line) in lines.iter().enumerate() {
                self.overlay.text(
                    22.0,
                    18.0 + index as f32 * 18.0,
                    14.0,
                    [0.8, 0.95, 0.8, 1.0],
                    line,
                );
            }
        }
        if let Some(text) = &self.tooltip {
            draw_tooltip(&mut self.overlay, size, self.pointer, text);
        }
        self.ui.draw(&mut self.overlay, &self.renderer, size);
        if self.ui.settings.show_fps && self.ui.shows_the_drive() {
            let text = format!("{:.0} fps", self.fps);
            let width = self.overlay.text_width(14.0, &text);
            let left = size.0 as f32 - width - 20.0;
            self.overlay
                .round_rect(left, 10.0, width + 12.0, 22.0, 4.0, [0.0, 0.0, 0.0, 0.6]);
            self.overlay.text(left + 6.0, 13.0, 14.0, [1.0; 4], &text);
        }
        self.overlay.draw(&self.renderer, &view, size);
        self.window.pre_present_notify();
        self.renderer.queue().present(target);
        self.dirty = false;
        if self.ui.shows_the_drive() {
            self.frames.count();
        }
        // The loading screen is on the window now; loading may take a while.
        if let Some(start) = self.pending.take() {
            match self.start(&start) {
                Ok(()) => {
                    self.ui.driving = true;
                    self.ui.open(Screen::Closed);
                }
                Err(error) => {
                    eprintln!("{error}");
                    self.ui.fail(error.to_string());
                }
            }
            self.keys.clear();
            self.last_frame = Instant::now();
            self.dirty = true;
        }
        Ok(())
    }

    /// Moves everything on by `seconds`.
    fn run(&mut self, seconds: f64) {
        self.time += seconds;
        self.content.advance(seconds);
        let held = self.held();
        self.camera = self.content.camera(&mut self.rig, seconds, held);
        let in_cab = self.rig.view() == Seen::Cab;
        // Leaving the cab lets go of everything in it.
        if !in_cab {
            self.release_cab();
            if self.tooltip.take().is_some() {
                self.cursors.show(&self.window, Shape::Arrow);
            }
        }
        if let Some(drive) = self.content.drive_mut() {
            let inside = self.rig.inside(drive.driver());
            drive.listen(&self.camera, inside);
        }
        self.title_wait -= seconds;
        if self.title_wait <= 0.0 {
            self.title_wait = 0.25;
            if let Some(status) = self.content.status() {
                self.window.set_title(&status);
            }
        }
    }

    /// Gives the browser page a fresh reading, a few times a second.
    fn tell_panel(&mut self, seconds: f64) {
        self.fps += (1.0 / seconds.max(1e-4) - self.fps) * 0.1;
        self.panel_wait -= seconds;
        if self.panel_wait > 0.0 {
            return;
        }
        self.panel_wait = 0.05;
        let Some(panel) = &self.panel else { return };
        let position = self.camera.position;
        let drive = match self.content.drive_mut().map(|drive| drive.gauges()) {
            Some(g) => format!(
                r#"{{"speed":{},"throttle":{},"reverser":{},"effort":{},"acceleration":{}}}"#,
                g.speed, g.throttle, g.reverser, g.effort, g.acceleration
            ),
            None => "null".to_owned(),
        };
        panel.publish(format!(
            r#"{{"name":{:?},"fps":{:.1},"view":{:?},"camera":[{},{},{}],"drive":{drive}}}"#,
            self.name,
            self.fps,
            self.rig.view().name(),
            position.x,
            position.y,
            position.z
        ));
    }
}

/// The camera's arrow for a key.
pub fn arrow(key: KeyCode) -> Option<Arrow> {
    Some(match key {
        KeyCode::ArrowUp => Arrow::Up,
        KeyCode::ArrowDown => Arrow::Down,
        KeyCode::ArrowLeft => Arrow::Left,
        KeyCode::ArrowRight => Arrow::Right,
        _ => return None,
    })
}

/// The camera a number key selects, as the game's drive mapper has them.
fn camera_key(key: KeyCode, shift: bool) -> Option<Seen> {
    Some(match key {
        KeyCode::Digit1 => Seen::Cab,
        KeyCode::Digit2 if shift => Seen::HeadOut,
        KeyCode::Digit2 => Seen::Front,
        KeyCode::Digit3 => Seen::Rear,
        KeyCode::Digit4 => Seen::Trackside,
        KeyCode::Digit5 => Seen::Passenger,
        KeyCode::Digit6 => Seen::Coupling,
        KeyCode::Digit7 => Seen::Yard,
        KeyCode::Digit8 => Seen::Free,
        _ => return None,
    })
}

/// The pointers of the cab: the arrow, the open hand and the closed hand.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    Arrow,
    Open,
    Closed,
    /// The route map's: points that can be switched, and a place to go to.
    Lever,
    Cross,
    Couple,
    Uncouple,
}

struct Cursors {
    lever: Cursor,
    cross: Cursor,
    open: Cursor,
    closed: Cursor,
    couple: Cursor,
    uncouple: Cursor,
    shown: Shape,
}

impl Cursors {
    /// The game's hands, or the system's where they cannot be read.
    fn load(game: Option<&Path>, event_loop: &ActiveEventLoop) -> Self {
        let hand = |file, fallback: CursorIcon| {
            game.and_then(|game| cursor::read(&game.join("data/cursors").join(file)))
                .and_then(|picture| {
                    let [x, y] = picture.hotspot;
                    CustomCursor::from_rgba(picture.rgba, picture.width, picture.height, x, y).ok()
                })
                .map_or(Cursor::Icon(fallback), |source| {
                    Cursor::Custom(event_loop.create_custom_cursor(source))
                })
        };
        Self {
            lever: hand("cursor_junctionlever.ani", CursorIcon::Pointer),
            cross: hand("cursor_ctrlr_crosshair.ani", CursorIcon::Crosshair),
            open: hand("cursor_handopen.ani", CursorIcon::Grab),
            closed: hand("cursor_handclose.ani", CursorIcon::Grabbing),
            couple: hand("cursor_couple.ani", CursorIcon::Pointer),
            uncouple: hand("cursor_uncouple.ani", CursorIcon::Pointer),
            shown: Shape::Arrow,
        }
    }

    fn show(&mut self, window: &Window, shape: Shape) {
        if self.shown == shape {
            return;
        }
        self.shown = shape;
        window.set_cursor(match shape {
            Shape::Arrow => Cursor::default(),
            Shape::Open => self.open.clone(),
            Shape::Closed => self.closed.clone(),
            Shape::Lever => self.lever.clone(),
            Shape::Cross => self.cross.clone(),
            Shape::Couple => self.couple.clone(),
            Shape::Uncouple => self.uncouple.clone(),
        });
    }
}

/// The name of what the pointer is over, below and right of it, kept inside the window.
fn draw_tooltip(overlay: &mut Overlay, size: (u32, u32), [x, y]: [f64; 2], text: &str) {
    const HEIGHT: f32 = 16.0;
    let width = overlay.text_width(HEIGHT, text) + 12.0;
    let left = (x as f32 + 24.0).min(size.0 as f32 - width).max(0.0);
    let top = (y as f32 + 24.0).min(size.1 as f32 - HEIGHT - 8.0).max(0.0);
    overlay.rect(left, top, width, HEIGHT + 8.0, [0.02, 0.03, 0.04, 0.88]);
    overlay.text(left + 6.0, top + 4.0, HEIGHT, [0.95, 0.95, 0.95, 1.0], text);
}

/// Prints the frame rate every few seconds.
struct FrameCounter {
    since: Instant,
    frames: u32,
}

impl FrameCounter {
    const SECONDS: f64 = 5.0;

    fn new() -> Self {
        Self {
            since: Instant::now(),
            frames: 0,
        }
    }

    fn count(&mut self) {
        self.frames += 1;
        let seconds = self.since.elapsed().as_secs_f64();
        if seconds >= Self::SECONDS {
            println!("{:.0} frames per second", f64::from(self.frames) / seconds);
            *self = Self::new();
        }
    }
}

fn present_mode(vsync: bool) -> wgpu::PresentMode {
    if vsync {
        wgpu::PresentMode::AutoVsync
    } else {
        wgpu::PresentMode::AutoNoVsync
    }
}
