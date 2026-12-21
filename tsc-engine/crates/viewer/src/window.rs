use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use glam::DVec3;
use render::{Camera, Overlay, Renderer};
use winit::application::ApplicationHandler;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Cursor, CursorIcon, CustomCursor, Window, WindowId};

use crate::args::Args;
use crate::chase;
use crate::cursor;
use crate::fleet;
use crate::hud::{Hud, Mode, Viewpoint};
use crate::loader::{Content, Result, open_gpu};
use crate::menu::{Menu, Outcome};
use crate::panel::{Command, Panel};

/// Metres per second.
const SPEED: f64 = 6.0;
const FAST_SPEED: f64 = 40.0;
/// How much faster to fly on a route.
const ROUTE_SPEED: f64 = 5.0;
/// Radians for each pixel of mouse movement.
const LOOK_SPEED: f64 = 0.003;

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
    hud_mode: Mode,
    /// Open while the player chooses a train.
    menu: Option<Menu>,
    content: Content,
    camera: Camera,
    keys: HashSet<KeyCode>,
    looking: bool,
    /// Where the pointer is in the window, pixels from the top left.
    pointer: [f64; 2],
    /// What the pointer is over in the cab.
    tooltip: Option<String>,
    cursors: Cursors,
    /// Follow the train.
    chasing: bool,
    /// Look from the driver's seat.
    in_cab: bool,
    /// Where the driver's head is turned: right and up, radians.
    head: [f32; 2],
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
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => view.resize(size.width, size.height),
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else {
                    return;
                };
                if event.state == ElementState::Pressed {
                    if key == KeyCode::Escape && view.menu.is_none() {
                        event_loop.exit();
                    }
                    if view.menu.is_some() {
                        if view.press_menu(key) {
                            event_loop.exit();
                        }
                        return;
                    }
                    if !event.repeat {
                        view.press(key);
                    }
                    view.keys.insert(key);
                } else {
                    view.keys.remove(&key);
                    if matches!(key, KeyCode::ArrowUp | KeyCode::ArrowDown)
                        && let Some((camera, _)) = view.content.chase_camera()
                    {
                        camera.stop_zoom();
                    }
                    if let Some(drive) = view.content.drive_mut() {
                        drive.key_up(key);
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                view.click(button, state == ElementState::Pressed);
            }
            WindowEvent::CursorMoved { position, .. } => {
                view.pointer = [position.x, position.y];
                view.point();
            }
            WindowEvent::CursorLeft { .. } => view.tooltip = None,
            WindowEvent::MouseWheel { delta, .. } => {
                // 120 units a notch, as the game gets them.
                let units = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines * 120.0,
                    MouseScrollDelta::PixelDelta(at) => at.y as f32,
                };
                if view.chasing
                    && !view.in_cab
                    && let Some((camera, _)) = view.content.chase_camera()
                {
                    camera.wheel(units);
                }
            }
            // Releases are not reported to a window without focus.
            WindowEvent::Focused(false) => {
                view.keys.clear();
                view.looking = false;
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
        {
            if view.in_cab
                && let Some([sideways, vertical]) = view.content.cab_turn()
            {
                // The head turns within what the cab allows.
                let (x, y) = ((x * LOOK_SPEED) as f32, (y * LOOK_SPEED) as f32);
                view.head[0] = (view.head[0] + x).clamp(-sideways, sideways);
                view.head[1] = (view.head[1] - y).clamp(-vertical, vertical);
                return;
            }
            let fast = view.camera_keys().fast;
            if view.chasing
                && !view.in_cab
                && let Some((camera, _)) = view.content.chase_camera()
            {
                camera.look(x as f32, y as f32, fast);
                return;
            }
            view.camera.yaw += (x * LOOK_SPEED) as f32;
            view.camera.pitch = (view.camera.pitch - (y * LOOK_SPEED) as f32).clamp(-1.55, 1.55);
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(view) = &self.view {
            view.window.request_redraw();
        }
    }
}

impl View {
    fn new(args: &Args, event_loop: &ActiveEventLoop) -> Result<Self> {
        let name = args.path.file_stem().unwrap_or_default().to_string_lossy();
        let attributes = Window::default_attributes()
            .with_title(name)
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
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);
        let mut renderer = Renderer::new(device, queue, config.format);
        let (mut content, camera) = Content::load(args, &mut renderer)?;
        let mut overlay = Overlay::new(&renderer);
        let hud = content
            .route_mut()
            .map(|route| Hud::load(route.game_folder(), &mut overlay, &renderer));
        // Without a train chosen on the command line, ask.
        let menu = (args.loco.is_none() && args.consist.is_none())
            .then(|| content.route_mut().map(|route| open_menu(route)))
            .flatten();
        let cursors = Cursors::load(
            content.route_mut().map(|route| route.game_folder()),
            event_loop,
        );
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
            hud_mode: args.hud,
            menu,
            content,
            camera,
            keys: HashSet::new(),
            looking: false,
            chasing: args.loco.is_some() || args.consist.is_some(),
            in_cab: args.cab,
            head: [0.0; 2],
            title_wait: 0.0,
            last_frame: Instant::now(),
            time: args.time,
            frames: FrameCounter::new(),
            panel: Panel::start(args.panel),
            name: args
                .path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            fps: 0.0,
            panel_wait: 0.0,
            debug: false,
        })
    }

    /// A key goes down while the menu is open. True if the program should end.
    fn press_menu(&mut self, key: KeyCode) -> bool {
        let Some(menu) = &mut self.menu else {
            return false;
        };
        match menu.key(key) {
            Outcome::Open => {}
            Outcome::Close => {
                // With nothing to drive yet, closing the menu has nothing to show.
                if self.content.drive_mut().is_none() {
                    return true;
                }
                self.menu = None;
            }
            Outcome::Start {
                spawn,
                train,
                start_time,
            } => {
                let started = self.content.route_mut().map(|route| {
                    let train = fleet::open(route.library(), &train)?;
                    route.set_time(start_time);
                    route.spawn(&mut self.renderer, &train, &spawn, 0.0)
                });
                match started {
                    Some(Ok(())) => {
                        self.menu = None;
                        self.chasing = true;
                    }
                    Some(Err(error)) => {
                        eprintln!("{error}");
                        menu.message = error.to_string();
                    }
                    None => {}
                }
            }
        }
        false
    }

    /// Whether the mouse works the cab: the view is from the driver's seat of a driven train.
    fn works_cab(&mut self) -> bool {
        self.in_cab && self.menu.is_none() && self.content.cab(self.head).is_some()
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

    fn click(&mut self, button: MouseButton, pressed: bool) {
        if button == MouseButton::Left {
            if !pressed {
                self.release_cab();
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
        // Any other button, and the left one away from the cab's controls, turns the view.
        self.looking = pressed;
        if pressed {
            self.tooltip = None;
            self.cursors.show(&self.window, Shape::Arrow);
        }
    }

    /// The pointer has moved: drags what is held, or says what it is over.
    fn point(&mut self) {
        if self.looking || !self.works_cab() {
            return;
        }
        let (at, aspect) = self.pointer_at();
        let held = self
            .content
            .drive_mut()
            .is_some_and(|drive| drive.cab_grabbed());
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
            KeyCode::F3 => self.hud_mode = self.hud_mode.toggle(Mode::Minimal),
            KeyCode::F4 => self.hud_mode = self.hud_mode.toggle(Mode::Full),
            // The game's engine information, shown with the HUD off.
            KeyCode::F5 => self.debug = !self.debug,
            _ => {}
        }
        if key == KeyCode::KeyM
            && let Some(route) = self.content.route_mut()
        {
            self.menu = Some(open_menu(route));
        }
        if key == KeyCode::KeyC {
            self.chasing = !self.chasing;
            self.in_cab = false;
        }
        if key == KeyCode::KeyV {
            self.in_cab = !self.in_cab;
            self.head = [0.0; 2];
        }
        // Outside the train the arrows move the camera and do not drive.
        let arrow = matches!(
            key,
            KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::ArrowLeft | KeyCode::ArrowRight
        );
        if self.chasing && !self.in_cab && arrow {
            // ASSUMPTION(Q65): left is towards the front of the train.
            let step = match key {
                KeyCode::ArrowLeft => -1,
                KeyCode::ArrowRight => 1,
                _ => 0,
            };
            if step != 0
                && self.camera_keys().modifier
                && let Some((camera, vehicles)) = self.content.chase_camera()
            {
                camera.step_target(step, vehicles);
            }
            return;
        }
        // Where the camera flies, the same keys move it; only in the cab or chasing do they drive.
        if (self.chasing || self.in_cab)
            && !matches!(key, KeyCode::KeyM | KeyCode::KeyC | KeyCode::KeyV)
        {
            let held = |left, right| self.keys.contains(&left) || self.keys.contains(&right);
            let modifiers = world::Modifiers {
                shift: held(KeyCode::ShiftLeft, KeyCode::ShiftRight),
                control: held(KeyCode::ControlLeft, KeyCode::ControlRight),
            };
            if let Some(drive) = self.content.drive_mut() {
                drive.key(key, modifiers);
            }
        }
    }

    /// The keys held that move the camera outside the train.
    // ASSUMPTION(Q65): which keys the game binds to the camera moves is not read.
    fn camera_keys(&self) -> chase::Keys {
        let held = |key| self.keys.contains(&key);
        chase::Keys {
            nearer: held(KeyCode::ArrowUp),
            further: held(KeyCode::ArrowDown),
            left: held(KeyCode::ArrowLeft),
            right: held(KeyCode::ArrowRight),
            fast: held(KeyCode::ShiftLeft) || held(KeyCode::ShiftRight),
            modifier: held(KeyCode::ControlLeft) || held(KeyCode::ControlRight),
        }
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
        self.time += seconds;
        self.obey_panel();
        self.content.advance(seconds);
        let cab = self.content.cab(self.head).filter(|_| self.in_cab);
        self.content.set_in_cab(cab.is_some());
        // Leaving the cab, or opening the menu, lets go of everything in it.
        if cab.is_none() || self.menu.is_some() {
            self.release_cab();
            if self.tooltip.take().is_some() {
                self.cursors.show(&self.window, Shape::Arrow);
            }
        }
        let keys = self.camera_keys();
        let chase = (cab.is_none() && self.chasing)
            .then(|| self.content.chase(seconds, keys))
            .flatten();
        match cab.or(chase) {
            Some(camera) => self.camera = camera,
            None => self.fly(seconds),
        }
        if let Some(drive) = self.content.drive_mut() {
            drive.listen(&self.camera, cab.is_some());
        }
        self.title_wait -= seconds;
        if self.title_wait <= 0.0 {
            self.title_wait = 0.25;
            if let Some(status) = self.content.status() {
                self.window.set_title(&status);
            }
        }
        self.content.update(&mut self.renderer, &self.camera, false);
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
        self.content
            .draw(&mut self.renderer, &view, size, &self.camera, self.time);
        self.overlay.clear();
        if let Some(menu) = &self.menu {
            menu.draw(&mut self.overlay, size);
        } else if let Some(hud) = &self.hud
            && self.hud_mode != Mode::Off
            && let Some(situation) = self.content.situation()
        {
            let view_point = if cab.is_some() {
                Viewpoint::Cab
            } else if self.chasing {
                Viewpoint::Chase
            } else {
                Viewpoint::Free
            };
            hud.draw(
                &mut self.overlay,
                size,
                self.hud_mode,
                view_point,
                &situation,
            );
        }
        if self.debug
            && self.hud_mode == Mode::Off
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
        self.overlay.draw(&self.renderer, &view, size);
        self.window.pre_present_notify();
        self.renderer.queue().present(target);
        self.frames.count();
        Ok(())
    }

    /// Does what the browser page asked.
    fn obey_panel(&mut self) {
        let Some(panel) = &self.panel else { return };
        for command in panel.take() {
            match command {
                Command::Throttle(value) => {
                    if let Some(drive) = self.content.drive_mut() {
                        drive.set_throttle(value);
                    }
                }
                Command::Reverser(value) => {
                    if let Some(drive) = self.content.drive_mut() {
                        drive.set_reverser(value);
                    }
                }
                Command::Chase(on) => {
                    self.chasing = on;
                    self.in_cab = false;
                }
                Command::Cab(on) => {
                    self.in_cab = on;
                    self.head = [0.0; 2];
                }
                Command::Camera([x, y, z, yaw, pitch]) => {
                    let mut position = DVec3::new(x, y, z);
                    position.y += self.content.ground_height(position).unwrap_or(0.0);
                    self.camera.position = position;
                    self.camera.yaw = yaw.to_radians() as f32;
                    self.camera.pitch = (pitch.to_radians() as f32).clamp(-1.55, 1.55);
                    self.chasing = false;
                    self.in_cab = false;
                }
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
            r#"{{"name":{:?},"fps":{:.1},"chasing":{},"cab":{},"camera":[{},{},{}],"drive":{drive}}}"#,
            self.name, self.fps, self.chasing, self.in_cab, position.x, position.y, position.z
        ));
    }

    fn fly(&mut self, seconds: f64) {
        let axis = |plus, minus| {
            f64::from(i8::from(self.keys.contains(&plus)) - i8::from(self.keys.contains(&minus)))
        };
        let direction = self.camera.forward().as_dvec3() * axis(KeyCode::KeyW, KeyCode::KeyS)
            + self.camera.right().as_dvec3() * axis(KeyCode::KeyD, KeyCode::KeyA)
            + DVec3::Y * axis(KeyCode::KeyE, KeyCode::KeyQ);
        let fast = self.keys.contains(&KeyCode::ShiftLeft);
        let mut speed = if fast { FAST_SPEED } else { SPEED };
        if matches!(self.content, Content::Route(_)) {
            speed *= ROUTE_SPEED;
        }
        self.camera.position += direction.normalize_or_zero() * speed * seconds;
    }
}

/// The pointers of the cab: the arrow, the open hand and the closed hand.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    Arrow,
    Open,
    Closed,
}

struct Cursors {
    open: Cursor,
    closed: Cursor,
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
            open: hand("cursor_handopen.ani", CursorIcon::Grab),
            closed: hand("cursor_handclose.ani", CursorIcon::Grabbing),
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

/// The menu of what can be started on this route.
pub fn open_menu(route: &crate::route::RouteView) -> Menu {
    // ASSUMPTION(Q24): steam engines have no physics yet, so they are not offered.
    let trains = fleet::list(route.library(), &["Steam"]);
    Menu::new(route.scenarios(), trains)
}
