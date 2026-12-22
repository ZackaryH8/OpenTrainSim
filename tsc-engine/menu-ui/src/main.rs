//! The game's own front-end menus, run in the Ruffle Flash player. Picking a quick drive and
//! pressing Play starts the viewer.

mod game;

/// What the viewer's `fleet`, which `game` borrows, expects to find here.
mod loader {
    pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
}

use std::any::Any;
use std::cell::RefCell;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use game::{Action, Game};
use ruffle_core::backend::navigator::{NullExecutor, NullNavigatorBackend};
use ruffle_core::context::UpdateContext;
use ruffle_core::events::{MouseButton as Button, MouseWheelDelta};
use ruffle_core::external::{ExternalInterfaceProvider, Value};
use ruffle_core::limits::ExecutionLimit;
use ruffle_core::tag_utils::movie_from_path;
use ruffle_core::{FloatDuration, Player, PlayerBuilder, PlayerEvent, PlayerMode, StageScaleMode};
use ruffle_render_wgpu::backend::{
    WgpuRenderBackend, create_wgpu_instance, request_adapter_and_device,
};
use ruffle_render_wgpu::descriptors::Descriptors;
use ruffle_render_wgpu::target::TextureTarget;
use ruffle_render_wgpu::wgpu;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

/// The movie is drawn at this size and stretched to the window.
const SIZE: (u32, u32) = (1280, 720);

struct Provider(Rc<RefCell<Game>>);

impl ExternalInterfaceProvider for Provider {
    fn call_method(&self, _: &mut UpdateContext<'_>, name: &str, args: &[Value]) -> Value {
        if std::env::var_os("MENU_TRACE").is_some() && !name.starts_with("Telemetry") {
            println!("call {name} {args:?}");
        }
        self.0.borrow_mut().call(name, args)
    }

    fn on_callback_available(&self, _: &str) {}

    fn get_id(&self) -> Option<String> {
        None
    }
}

type Surface = (Rc<Window>, softbuffer::Surface<Rc<Window>, Rc<Window>>);

struct App {
    game: Rc<RefCell<Game>>,
    player: Arc<Mutex<Player>>,
    executor: NullExecutor,
    window: Option<Surface>,
    /// In movie pixels.
    mouse: (f64, f64),
    last: Instant,
}

impl App {
    fn send(&mut self, event: PlayerEvent) {
        self.player.lock().unwrap().handle_event(event);
    }

    fn frame(&mut self, event_loop: &ActiveEventLoop) {
        let elapsed = self.last.elapsed().as_secs_f64().min(0.1);
        self.last = Instant::now();
        let replies = std::mem::take(&mut self.game.borrow_mut().replies);
        let image = {
            let mut player = self.player.lock().unwrap();
            for method in replies {
                // Each reply method takes one boolean.
                player.invoke_root(&method, vec![Value::Bool(true)]);
            }
            player.preload(&mut ExecutionLimit::none());
            player.tick(FloatDuration::from_millis(elapsed * 1000.0));
            player.render();
            <dyn Any>::downcast_mut::<WgpuRenderBackend<TextureTarget>>(player.renderer_mut())
                .and_then(|renderer| renderer.capture_frame())
        };
        self.executor.run();
        if self.game.borrow().action.is_some() {
            event_loop.exit();
        }
        let (Some(image), Some((window, surface))) = (image, self.window.as_mut()) else {
            return;
        };
        let size = window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return;
        };
        let Ok(()) = surface.resize(width, height) else {
            return;
        };
        let Ok(mut buffer) = surface.buffer_mut() else {
            return;
        };
        for y in 0..size.height {
            for x in 0..size.width {
                let [r, g, b, _] = image
                    .get_pixel(x * SIZE.0 / size.width, y * SIZE.1 / size.height)
                    .0;
                buffer[(y * size.width + x) as usize] = u32::from_be_bytes([0, r, g, b]);
            }
        }
        let _ = buffer.present();
    }

    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn std::error::Error>> {
        let attributes = Window::default_attributes()
            .with_title("Train Simulator")
            .with_inner_size(winit::dpi::PhysicalSize::new(SIZE.0, SIZE.1));
        let window = Rc::new(event_loop.create_window(attributes)?);
        let context = softbuffer::Context::new(window.clone())?;
        let surface = softbuffer::Surface::new(&context, window.clone())?;
        self.window = Some((window, surface));
        Ok(())
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Err(error) = self.open(event_loop) {
            eprintln!("cannot open a window: {error}");
            event_loop.exit();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let (x, y) = self.mouse;
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.frame(event_loop),
            WindowEvent::CursorMoved { position, .. } => {
                let Some((window, _)) = &self.window else {
                    return;
                };
                let size = window.inner_size();
                self.mouse = (
                    position.x * f64::from(SIZE.0) / f64::from(size.width.max(1)),
                    position.y * f64::from(SIZE.1) / f64::from(size.height.max(1)),
                );
                let (x, y) = self.mouse;
                self.send(PlayerEvent::MouseMove { x, y });
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => self.send(match state {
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
            WindowEvent::MouseWheel { delta, .. } => {
                let delta = match delta {
                    MouseScrollDelta::LineDelta(_, y) => MouseWheelDelta::Lines(f64::from(y)),
                    MouseScrollDelta::PixelDelta(p) => MouseWheelDelta::Pixels(p.y),
                };
                self.send(PlayerEvent::MouseWheel { delta });
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some((window, _)) = &self.window {
            window.request_redraw();
        }
        let next = Instant::now() + Duration::from_millis(33);
        event_loop.set_control_flow(ControlFlow::WaitUntil(next));
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::ERROR)
        .init();
    let game_folder = match std::env::args_os().nth(1) {
        Some(folder) => PathBuf::from(folder),
        None => Path::new(&std::env::var_os("HOME").ok_or("HOME is not set")?)
            .join(".local/share/Steam/steamapps/common/RailWorks"),
    };
    let movies = game_folder.join("data/scaleform");
    let game = Rc::new(RefCell::new(Game::new(&game_folder)));

    let backends = wgpu::Backends::VULKAN;
    let instance = create_wgpu_instance(backends, wgpu::BackendOptions::default(), None);
    let (adapter, device, queue) = futures::executor::block_on(request_adapter_and_device(
        backends,
        &instance,
        None,
        wgpu::PowerPreference::HighPerformance,
    ))
    .map_err(|error| error.to_string())?;
    let descriptors = Arc::new(Descriptors::new(instance, adapter, device, queue));
    let target = TextureTarget::new(&descriptors.device, SIZE).map_err(|e| e.to_string())?;
    let executor = NullExecutor::new();
    let movie = movie_from_path(movies.join("RS_2013_MenuSystemMaster.swf"), None)
        .map_err(|error| error.to_string())?;
    let player = PlayerBuilder::new()
        .with_renderer(WgpuRenderBackend::new(descriptors, target).map_err(|e| e.to_string())?)
        .with_navigator(NullNavigatorBackend::with_base_path(&movies, &executor)?)
        .with_external_interface(Box::new(Provider(game.clone())))
        .with_movie(movie)
        .with_viewport_dimensions(SIZE.0, SIZE.1, 1.0)
        .with_autoplay(true)
        .with_player_mode(PlayerMode::Debug)
        .with_scale_mode(StageScaleMode::ShowAll, true)
        .build();
    fonts(&mut player.lock().unwrap(), &movies)?;

    let mut app = App {
        game: game.clone(),
        player,
        executor,
        window: None,
        mouse: (0.0, 0.0),
        last: Instant::now(),
    };
    EventLoop::new()?.run_app(&mut app)?;
    drop(app);

    let action = game.borrow_mut().action.take();
    if let Some(Action::Play(arguments)) = action {
        let viewer = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/release/viewer");
        println!("{} {arguments:?}", viewer.display());
        std::process::Command::new(&viewer)
            .args(&arguments)
            .status()
            .map_err(|error| format!("{}: {error}", viewer.display()))?;
    }
    Ok(())
}

/// Registers the fonts of the English font library under the names the movies use.
fn fonts(player: &mut Player, movies: &Path) -> Result<(), Box<dyn std::error::Error>> {
    use ruffle_core::swf;
    let data = std::fs::read(movies.join("fonts_en.swf"))?;
    let buf = swf::decompress_swf(&data[..])?;
    let movie = swf::parse_swf(&buf)?;
    let encoding = swf::UTF_8;
    for tag in &movie.tags {
        if let swf::Tag::DefineFont2(font) = tag {
            let name = font.name.to_str_lossy(encoding).into_owned();
            let mut names = vec![name.clone()];
            if name.starts_with("Exo") {
                names.push("$TitleFont".into());
            }
            if name.starts_with("Bree") {
                names.push("$SmallFont".into());
            }
            for alias in &names {
                let mut font = (**font).clone();
                font.name = swf::SwfStr::from_utf8_str(alias);
                player.register_device_font(ruffle_core::backend::ui::FontDefinition::SwfTag(
                    font, encoding,
                ));
            }
        }
    }
    Ok(())
}
