use std::error::Error;
use std::path::Path;

use assets::Texture;
use glam::{DVec3, Mat3};
use render::{Batch, Camera, GpuModel, NodePose, Placement, REQUIRED_FEATURES, Renderer, Scene};

use crate::animate::{Update, apply};
use crate::args::{Args, FOV, default_camera};
use crate::chase::{self, ChaseCamera};
use crate::route::RouteView;

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Opens the GPU, using one that can draw to `surface` if given.
pub async fn open_gpu(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue)> {
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: surface,
            ..Default::default()
        })
        .await?;
    let info = adapter.get_info();
    println!("GPU: {} ({:?})", info.name, info.backend);
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            required_features: REQUIRED_FEATURES,
            required_limits: adapter.limits(),
            ..Default::default()
        })
        .await?;
    Ok((adapter, device, queue))
}

/// What is shown.
pub enum Content {
    /// A model, and where its nodes are.
    Model(Box<(GpuModel, NodePose)>),
    Route(Box<RouteView>),
}

impl Content {
    /// Loads what is named on the command line, and the camera to start with.
    pub fn load(args: &Args, renderer: &mut Renderer) -> Result<(Self, Camera)> {
        if !args.path.is_dir() {
            let (model, pose, camera) = load_model(args, renderer)?;
            return Ok((Self::Model(Box::new((model, pose))), camera));
        }
        let mut route = RouteView::open(args, renderer)?;
        if let Some(consist) = &args.consist {
            spawn_from_args(&mut route, args, consist, renderer)?;
        }
        if let Some(drive) = route.drive_mut() {
            for (name, value) in &args.set {
                drive.set_control(name, *value);
            }
        }
        // A train that is driven is where the action is.
        let chase = (args.loco.is_some() || args.consist.is_some())
            .then(|| route.chase(0.0, chase::Keys::default()))
            .flatten();
        let camera = match args.camera {
            Some(mut camera) => {
                camera.position.y += route.height(camera.position).unwrap_or(0.0);
                camera
            }
            None if args.cab && route.cab([0.0; 2]).is_some() => {
                route.cab([0.0; 2]).expect("checked above")
            }
            None if chase.is_some() => chase.expect("checked above"),
            None => {
                let (position, yaw) = route.start()?;
                Camera {
                    position,
                    yaw,
                    pitch: -0.5,
                    fov: FOV,
                }
            }
        };
        Ok((Self::Route(Box::new(route)), camera))
    }

    /// The route, if that is what is shown.
    pub fn route_mut(&mut self) -> Option<&mut RouteView> {
        match self {
            Self::Route(route) => Some(route),
            Self::Model(_) => None,
        }
    }

    /// Moves the train.
    pub fn advance(&mut self, seconds: f64) {
        if let Self::Route(route) = self {
            route.advance(seconds);
        }
    }

    /// Height of the ground under `position`, on a route.
    pub fn ground_height(&self, position: DVec3) -> Option<f64> {
        match self {
            Self::Route(route) => route.height(position),
            Self::Model(_) => None,
        }
    }

    /// The driver's controls, if a train is driven.
    pub fn drive_mut(&mut self) -> Option<&mut crate::drive::Drive> {
        match self {
            Self::Route(route) => route.drive_mut(),
            Self::Model(_) => None,
        }
    }

    pub fn status(&self) -> Option<String> {
        match self {
            Self::Route(route) => route.status(),
            Self::Model(_) => None,
        }
    }

    /// What the HUD shows, if a train is driven.
    pub fn situation(&self) -> Option<crate::hud::Situation> {
        match self {
            Self::Route(route) => route.situation(),
            Self::Model(_) => None,
        }
    }

    pub fn debug_lines(&self) -> Option<Vec<String>> {
        match self {
            Self::Route(route) => route.debug_lines(),
            Self::Model(_) => None,
        }
    }

    /// Whether the camera is in the driver's seat.
    pub fn set_in_cab(&mut self, in_cab: bool) {
        if let Self::Route(route) = self {
            route.set_in_cab(in_cab);
        }
    }

    /// The view from the driver's seat, turned by `head`.
    pub fn cab(&self, head: [f32; 2]) -> Option<Camera> {
        match self {
            Self::Route(route) => route.cab(head),
            Self::Model(_) => None,
        }
    }

    /// The node of the cab model that the mouse points at.
    pub fn cab_node(&self, camera: &Camera, at: [f32; 2], aspect: f32) -> Option<String> {
        match self {
            Self::Route(route) => route.cab_node(camera, at, aspect).map(str::to_owned),
            Self::Model(_) => None,
        }
    }

    /// How far the driver can turn their head.
    pub fn cab_turn(&self) -> Option<[f32; 2]> {
        match self {
            Self::Route(route) => route.cab_turn(),
            Self::Model(_) => None,
        }
    }

    /// The camera that follows the train, `seconds` on.
    pub fn chase(&mut self, seconds: f64, keys: chase::Keys) -> Option<Camera> {
        match self {
            Self::Route(route) => route.chase(seconds, keys),
            Self::Model(_) => None,
        }
    }

    /// The camera outside the train, and how many vehicles the train has.
    pub fn chase_camera(&mut self) -> Option<(&mut ChaseCamera, usize)> {
        match self {
            Self::Route(route) => route.chase_camera(),
            Self::Model(_) => None,
        }
    }

    /// Loads what the camera needs. With `wait`, only returns when all of it is there.
    pub fn update(&mut self, renderer: &mut Renderer, camera: &Camera, wait: bool) {
        if let Self::Route(route) = self {
            route.update(renderer, camera, wait);
        }
    }

    pub fn draw(
        &self,
        renderer: &mut Renderer,
        target: &wgpu::TextureView,
        size: (u32, u32),
        camera: &Camera,
        time: f64,
    ) {
        match self {
            Self::Model(shown) => {
                let (model, pose) = &**shown;
                let poses = [Some(pose)];
                let placements = [Placement {
                    position: DVec3::ZERO,
                    axes: Mat3::IDENTITY,
                }];
                let batches = [Batch {
                    model,
                    placements: &placements,
                    poses: &poses,
                }];
                let scene = Scene {
                    batches: &batches,
                    ground: None,
                };
                renderer.render(target, size, camera, time, &scene);
            }
            Self::Route(route) => route.draw(renderer, target, size, camera, time),
        }
    }
}

fn load_model(args: &Args, renderer: &mut Renderer) -> Result<(GpuModel, NodePose, Camera)> {
    let (gpu_model, model) = open_model(&args.path, &args.hidden, renderer)?;
    let mut pose = gpu_model.rest_pose();
    for (file, seconds) in &args.poses {
        let animation = assets::read_animation(&std::fs::read(file)?)
            .map_err(|error| format!("{}: {error}", file.display()))?;
        let poses = animation.sample(*seconds).map(|pose| animation::NodePose {
            node: pose.node.to_owned(),
            translation: pose.translation,
            rotation: pose.rotation,
            mirrored: pose.mirrored,
        });
        let update = Update {
            poses: poses.collect(),
            ..Update::default()
        };
        for change in &update.poses {
            if !gpu_model.has_node(&change.node) {
                eprintln!("there is no node called {}", change.node);
            }
        }
        apply(&gpu_model, &mut pose, &update);
    }
    let camera = args
        .camera
        .unwrap_or_else(|| default_camera(model.min, model.max));
    Ok((gpu_model, pose, camera))
}

/// Reads a model and puts it on the GPU, leaving out the `hidden` nodes.
pub fn open_model(
    path: &Path,
    hidden: &[String],
    renderer: &mut Renderer,
) -> Result<(GpuModel, assets::Model)> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    // Add-on packs scramble their models; the key is in the pack, found from the file's path.
    let key = pack_key(path);
    let model = assets::read_model_with_key(&bytes, key.as_deref())
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let folder = path.parent().unwrap_or(Path::new(""));
    let uploader = renderer.uploader().clone();
    let mut gpu_model = GpuModel::new(&uploader, &model, |name| {
        load_texture(folder, name)
            .and_then(|texture| Ok(uploader.texture(&texture).ok_or("does not fit the GPU")?))
            .inspect_err(|error| eprintln!("texture {name}: {error}"))
            .ok()
    });
    renderer.prepare(&gpu_model);
    for name in hidden {
        if !gpu_model.set_visible(name, false) {
            eprintln!("there is no node called {name}");
        }
    }
    let triangles: u32 = model.draws.iter().map(|draw| draw.index_count / 3).sum();
    println!(
        "{} draws, {triangles} triangles, {} materials",
        model.draws.len(),
        model.materials.len()
    );
    Ok((gpu_model, model))
}

/// The key of the pack a model file is in, if its path is `.../Assets/<Provider>/<Product>/...`.
fn pack_key(path: &Path) -> Option<std::sync::Arc<[u8]>> {
    let path = std::path::absolute(path).ok()?;
    let assets = path.ancestors().find(|folder| {
        folder
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("Assets"))
    })?;
    let mut parts = path.strip_prefix(assets).ok()?.components();
    let provider = parts.next()?.as_os_str().to_str()?;
    let product = parts.next()?.as_os_str().to_str()?;
    assets::Library::new(assets).pack_key(provider, product)
}

fn load_texture(folder: &Path, name: &str) -> Result<Texture> {
    // A bare file name has the empty path as its folder, which has no parent to follow `..` to.
    let folder = std::path::absolute(folder.join("."))?;
    let path = assets::resolve_texture(&folder, name).ok_or("not found")?;
    Ok(assets::read_texture(&std::fs::read(path)?)?)
}

/// Puts the `--consist` train on the `--scenario` and `--spawn` start.
fn spawn_from_args(
    route: &mut RouteView,
    args: &Args,
    consist: &Path,
    renderer: &mut Renderer,
) -> Result<()> {
    let scenarios = route.scenarios();
    let scenario = match &args.scenario {
        Some(wanted) => scenarios.iter().find(|scenario| {
            scenario
                .folder
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with(wanted.as_str()))
        }),
        None => scenarios.first(),
    }
    .ok_or("the route has no scenario like that with a place to start a train")?;
    let spawn = scenario.spawns.get(args.spawn).ok_or_else(|| {
        format!(
            "{} has {} starts, so --spawn {} is too many",
            scenario.name,
            scenario.spawns.len(),
            args.spawn
        )
    })?;
    println!("starting at {} in {}", spawn.name, scenario.name);
    let train = crate::fleet::open(route.library(), consist)?;
    route.set_time(scenario.start_time);
    route.spawn(renderer, &train, spawn, args.throttle)
}
