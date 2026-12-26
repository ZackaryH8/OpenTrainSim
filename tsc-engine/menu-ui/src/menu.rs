//! The Flash player with the menu movie in it, drawing to a window or to a picture.

use std::any::Any;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use ruffle_core::backend::navigator::{NullExecutor, NullNavigatorBackend};
use ruffle_core::context::UpdateContext;
use ruffle_core::events::TextControlCode;
use ruffle_core::external::{ExternalInterfaceProvider, Value};
use ruffle_core::limits::ExecutionLimit;
use ruffle_core::tag_utils::movie_from_path;
use ruffle_core::{
    FloatDuration, Player, PlayerBuilder, PlayerEvent, PlayerMode, StageScaleMode,
    ViewportDimensions,
};
use ruffle_render_wgpu::backend::{
    WgpuRenderBackend, create_wgpu_instance, request_adapter_and_device,
};
use ruffle_render_wgpu::descriptors::Descriptors;
use ruffle_render_wgpu::target::{RenderTarget, SwapChainTarget, TextureTarget};
use ruffle_render_wgpu::wgpu;
use winit::keyboard::{Key, NamedKey};
use winit::window::Window;

use crate::game::Game;

/// Our own page and the dark theme, from `pages/`.
const PAGE: (&[u8], &str) = (
    include_bytes!("../pages/OpenTrainSimMenu.abc"),
    "OpenTrainSimMenu",
);

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// A drawn frame of the movie.
pub type Image = image::RgbaImage;

struct Provider(Rc<RefCell<Game>>);

impl ExternalInterfaceProvider for Provider {
    fn call_method(&self, _: &mut UpdateContext<'_>, name: &str, args: &[Value]) -> Value {
        let started = Instant::now();
        let answer = self.0.borrow_mut().call(name, args);
        if std::env::var_os("MENU_TRACE").is_some() && !name.starts_with("Telemetry") {
            let time = started.elapsed().as_secs_f64() * 1000.0;
            println!("call {time:.2} ms {name} {args:?}");
        }
        answer
    }

    fn on_callback_available(&self, _: &str) {}

    fn get_id(&self) -> Option<String> {
        None
    }
}

pub struct Menu {
    pub game: Rc<RefCell<Game>>,
    player: Arc<Mutex<Player>>,
    executor: NullExecutor,
    /// Whether our page has been added, which needs the movie to have started.
    extended: bool,
    last: Instant,
    /// How long running and drawing the movie took, frame by frame, for the `times` step.
    pub times: [Vec<Duration>; 2],
}

impl Menu {
    /// The menu drawn straight to `window`.
    pub fn in_window(game: Rc<RefCell<Game>>, movies: &Path, window: Arc<Window>) -> Result<Self> {
        let size = window.inner_size();
        let size = (size.width.max(1), size.height.max(1));
        let (descriptors, surface) = graphics(Some(window))?;
        let surface = surface.ok_or("the window has no surface")?;
        let target = SwapChainTarget::new(surface, &descriptors.adapter, size, &descriptors.device);
        Self::new(game, movies, descriptors, target)
    }

    /// The menu drawn to pictures of `size`, for tests.
    pub fn in_picture(game: Rc<RefCell<Game>>, movies: &Path, size: (u32, u32)) -> Result<Self> {
        let (descriptors, _) = graphics(None)?;
        let target = TextureTarget::new(&descriptors.device, size).map_err(|e| e.to_string())?;
        Self::new(game, movies, descriptors, target)
    }

    fn new<T: RenderTarget>(
        game: Rc<RefCell<Game>>,
        movies: &Path,
        descriptors: Arc<Descriptors>,
        target: T,
    ) -> Result<Self> {
        let (width, height) = (target.width(), target.height());
        let executor = NullExecutor::new();
        let movie = movie_from_path(movies.join("RS_2013_MenuSystemMaster.swf"), None)
            .map_err(|error| error.to_string())?;
        let renderer = WgpuRenderBackend::new(descriptors, target).map_err(|e| e.to_string())?;
        let player = PlayerBuilder::new()
            .with_renderer(renderer)
            .with_navigator(NullNavigatorBackend::with_base_path(movies, &executor)?)
            .with_external_interface(Box::new(Provider(game.clone())))
            .with_movie(movie)
            .with_viewport_dimensions(width, height, 1.0)
            .with_autoplay(true)
            .with_player_mode(PlayerMode::Release)
            .with_scale_mode(StageScaleMode::ShowAll, true)
            .build();
        fonts(&mut player.lock().unwrap(), movies)?;
        Ok(Self {
            game,
            player,
            executor,
            extended: false,
            last: Instant::now(),
            times: Default::default(),
        })
    }

    fn player(&self) -> MutexGuard<'_, Player> {
        self.player.lock().unwrap()
    }

    pub fn send(&self, event: PlayerEvent) {
        self.player().handle_event(event);
    }

    /// Advances the movie to now. Returns whether it has to be drawn, and when to run it next.
    pub fn run(&mut self) -> (bool, Duration) {
        // After a stall, carry on from there instead of catching up.
        let elapsed = self.last.elapsed().min(Duration::from_millis(100));
        self.last = Instant::now();
        let replies = std::mem::take(&mut self.game.borrow_mut().replies);
        let result = {
            let mut player = self.player.lock().unwrap();
            for method in replies {
                // All but this one take a boolean.
                let arguments = match method.as_str() {
                    "replaceLiveImage" => vec![],
                    _ => vec![Value::Bool(true)],
                };
                player.invoke_root(&method, arguments);
            }
            let methods = std::mem::take(&mut self.game.borrow_mut().screen_replies);
            for method in methods {
                player.call_internal_interface("tellScreen", [Value::String(method)]);
            }
            player.preload(&mut ExecutionLimit::none());
            player.tick(FloatDuration::from_millis(elapsed.as_secs_f64() * 1000.0));
            // Not before the movie has started.
            if !self.extended {
                self.extended = player.add_script(PAGE.0, PAGE.1);
            }
            let changed = self.game.borrow().previews.changed();
            (
                player.needs_render() || changed,
                player.time_til_next_frame(),
            )
        };
        self.executor.run();
        if crate::script::text().is_some() {
            self.times[0].push(self.last.elapsed());
        }
        result
    }

    pub fn draw(&mut self) {
        let started = Instant::now();
        self.player().render();
        if crate::script::text().is_some() {
            self.times[1].push(started.elapsed());
        }
    }

    /// The last frame drawn, when drawing to pictures.
    pub fn picture(&self) -> Option<Image> {
        <dyn Any>::downcast_mut::<WgpuRenderBackend<TextureTarget>>(self.player().renderer_mut())?
            .capture_frame()
    }

    pub fn resize(&self, width: u32, height: u32) {
        self.player().set_viewport_dimensions(ViewportDimensions {
            width: width.max(1),
            height: height.max(1),
            scale_factor: 1.0,
        });
    }

    /// Typing, for the movies' search boxes and names.
    pub fn key(&self, key: &Key, text: Option<&str>) {
        let control = match key {
            Key::Named(NamedKey::Backspace) => Some(TextControlCode::Backspace),
            Key::Named(NamedKey::Delete) => Some(TextControlCode::Delete),
            Key::Named(NamedKey::ArrowLeft) => Some(TextControlCode::MoveLeft),
            Key::Named(NamedKey::ArrowRight) => Some(TextControlCode::MoveRight),
            Key::Named(NamedKey::Enter) => Some(TextControlCode::Enter),
            _ => None,
        };
        match control {
            Some(code) => self.send(PlayerEvent::TextControl { code }),
            None => {
                for codepoint in text.unwrap_or_default().chars() {
                    if !codepoint.is_control() {
                        self.send(PlayerEvent::TextInput { codepoint });
                    }
                }
            }
        }
    }
}

/// The graphics device, and the surface of `window` if one is given.
fn graphics(
    window: Option<Arc<Window>>,
) -> Result<(Arc<Descriptors>, Option<wgpu::Surface<'static>>)> {
    let backends = wgpu::Backends::VULKAN;
    let instance = create_wgpu_instance(backends, wgpu::BackendOptions::default(), None);
    let surface = window.map(|w| instance.create_surface(w)).transpose()?;
    let (adapter, device, queue) = futures::executor::block_on(request_adapter_and_device(
        backends,
        &instance,
        surface.as_ref(),
        wgpu::PowerPreference::HighPerformance,
    ))
    .map_err(|error| error.to_string())?;
    let descriptors = Descriptors::new(instance, adapter, device, queue);
    Ok((Arc::new(descriptors), surface))
}

/// Registers the fonts of the English font library under the names the movies use.
fn fonts(player: &mut Player, movies: &Path) -> Result<()> {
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
