//! Draws one frame without a window and saves it as a picture.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use render::{Antialiasing, Camera, Renderer, most_samples};
use winit::keyboard::KeyCode;

use crate::args::Args;
use crate::camera::{Rig, View, base_fov};
use crate::dash;
use crate::hud::{Hud, Mode, Viewpoint};
use crate::loader::{Content, Result, open_gpu, start_rig};
use crate::task_list::{TaskList, WIDTH};
use crate::ui::settings::Settings;
use crate::ui::{Screen, Ui};
use crate::window::arrow;

const SIZE: (u32, u32) = (1280, 720);
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// What is drawn without a window, and what draws it.
pub struct Opened {
    pub device: wgpu::Device,
    pub renderer: Renderer,
    pub content: Content,
    pub camera: Camera,
    pub rig: Rig,
}

/// Opens the GPU without a window and loads what the command line names.
pub fn open(args: &Args) -> Result<Opened> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let (adapter, device, queue) = pollster::block_on(open_gpu(&instance, None))?;
    let samples = most_samples(&adapter, &device, FORMAT);
    let mut renderer = Renderer::new(device.clone(), queue, FORMAT, samples);
    crate::route::load_named_shaders(&mut renderer, &world::install_dir());
    if let Some(level) = args.antialiasing {
        renderer.set_antialiasing(Antialiasing::of_level(level));
    }
    if let Some(pixels) = args.textures {
        renderer.uploader().set_largest_texture(pixels);
    }
    let (content, mut camera) = Content::load(args, &mut renderer)?;
    camera.fov = base_fov(args.set_fov, SIZE);
    let rig = start_rig(args, camera, camera.fov);
    Ok(Opened {
        device,
        renderer,
        content,
        camera,
        rig,
    })
}

/// A picture to draw to, which can be read afterwards.
pub fn target(device: &wgpu::Device, (width, height): (u32, u32)) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("screenshot"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

pub fn run(args: &Args, output: &Path) -> Result<()> {
    let Opened {
        device,
        mut renderer,
        mut content,
        mut camera,
        mut rig,
    } = open(args)?;
    // Clicks land where the seat chosen shows them.
    let seated = !args.clicks.is_empty();
    if seated {
        press_arrows(args, &mut content, &mut rig);
    }
    if let Some(route) = content.route_mut() {
        route.look_from_train();
    }
    // `--time` runs the train too.
    run_for(args, &mut content, &mut rig);
    // A camera given on the command line stays exactly there.
    if args.camera.is_none() || args.view.is_some() {
        // In a scenario the camera has kept up with its script already.
        let since = if args.scenario.is_some() {
            0.0
        } else {
            args.time
        };
        camera = content.camera(&mut rig, since, Default::default());
        // Arrows among the `--keys` go to the camera, each with time to finish what it starts.
        if !seated && let Some(moved) = press_arrows(args, &mut content, &mut rig) {
            camera = moved;
        }
    }
    if let Some(status) = content.status() {
        println!("{status}");
    }
    content.update(&mut renderer, &camera, true);
    // The trackside shot was chosen before there was scenery to hide the line.
    if rig.view() == View::Trackside {
        rig.select(View::Trackside);
        camera = content.camera(&mut rig, args.time, Default::default());
        content.update(&mut renderer, &camera, true);
    }

    if let Some(route) = content.route_mut() {
        /// Seconds after which a chimney's smoke is all there.
        const LIT: f64 = 30.0;
        route.light_chimneys(LIT);
    }
    let target = target(&device, SIZE);
    let view = target.create_view(&Default::default());
    content.draw(&mut renderer, &view, SIZE, &camera, args.time);
    // The window asks what to drive unless the command line said.
    let screen = match args.ui.as_deref() {
        Some("pause") => Screen::Pause,
        Some("settings") => Screen::Settings,
        Some("controls") => Screen::Controls,
        Some("map" | "tasks") => Screen::Closed,
        Some(_) => Screen::Setup,
        None if args.loco.is_none()
            && args.consist.is_none()
            && args.scenario.is_none()
            && matches!(content, Content::Empty | Content::Route(_)) =>
        {
            Screen::Setup
        }
        None => Screen::Closed,
    };
    // Reads the unit distances and speeds are in.
    if let Some(route) = content.route_mut() {
        route.show_hud(args.hud);
    }
    let mut overlay = render::Overlay::new(&renderer);
    if screen != Screen::Closed {
        let game = content
            .route_mut()
            .map_or_else(world::install_dir, |route| route.game_folder().to_owned());
        // Not the player's settings, so that a picture is the same for everyone.
        let mut ui = Ui::new(&game, Settings::default());
        if content.route_mut().is_some() {
            ui.show_route(&std::path::absolute(&args.path)?);
        }
        ui.driving = content.drive_mut().is_some();
        ui.open(screen);
        ui.wait();
        ui.draw(&mut overlay, &renderer, SIZE);
    } else if args.ui.as_deref() == Some("map") {
        let route = content.route_mut().ok_or("the map needs a route")?;
        let map = route.load_map(&mut overlay, &renderer);
        let (Some(mut map), Some(live)) = (map, route.on_map()) else {
            return Err("the map needs a train on the route".into());
        };
        map.open(&live, SIZE);
        // `MAP_ZOOM` turns the wheel that many notches at the middle, down if below 0.
        let notches = std::env::var("MAP_ZOOM").ok().and_then(|n| n.parse().ok());
        let notches: i32 = notches.unwrap_or(0);
        map.point([SIZE.0, SIZE.1].map(|side| f64::from(side) / 2.0), SIZE);
        for _ in 0..notches.abs() {
            map.wheel(notches as f32);
        }
        map.update(2.0, &live, SIZE);
        map.draw(&mut overlay, &live, SIZE);
    } else if let Some(situation) = content.situation()
        && let Some(route) = content.route_mut()
    {
        // `--hud` picks how much; the game's own pictures are kept for comparing with it.
        if std::env::var_os("CLASSIC_HUD").is_some() {
            let hud = Hud::load(route.game_folder(), &mut overlay, &renderer);
            let view_point = Viewpoint::of(rig.view());
            hud.draw(&mut overlay, SIZE, args.hud, view_point, &situation);
        } else if args.hud != Mode::Off {
            dash::draw(
                &mut overlay,
                SIZE,
                Ui::hud_scale(SIZE.1),
                args.hud,
                &situation,
            );
        }
    }
    if screen == Screen::Closed
        && args.ui.as_deref() != Some("map")
        && let Some(route) = content.route_mut()
    {
        let mut beside = 0.0;
        if args.ui.is_some() {
            let mut tasks = TaskList::new(route.game_folder(), &mut overlay, &renderer);
            tasks.toggle();
            let live = route.on_map().ok_or("the task list needs a train")?;
            tasks.update(0.0, &live);
            // `TASK` clicks that row of the list, the first being 1.
            let row = std::env::var("TASK").ok().and_then(|row| row.parse().ok());
            if let Some(row) = row.and_then(|row: usize| row.checked_sub(1)) {
                let picked = tasks.pick(row).ok_or("the task list has no such row")?;
                route.pick_task(Some(picked));
            }
            tasks.set_offers(route.offers());
            let scale = Ui::hud_scale(SIZE.1);
            let classic = std::env::var_os("CLASSIC_HUD").is_some();
            // As in the window, the list lies over it.
            if let Some(sign) = route.target_sign() {
                tasks.draw_sign(&mut overlay, &sign, &camera, SIZE, scale, classic);
            }
            let about = route.about().ok_or("the task list needs a scenario")?;
            if classic {
                tasks.draw(&mut overlay, &about, SIZE, scale);
            } else {
                tasks.draw_modern(&mut overlay, &about, SIZE, scale);
            }
            beside = WIDTH * Ui::hud_scale(SIZE.1);
        }
        route.draw_scenario(&mut overlay, &renderer, SIZE, args.hud != Mode::Off, beside);
    }
    overlay.draw(&renderer, &view, SIZE);

    let pixels = read_back(&device, renderer.queue(), &target, target.size())?;
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(output)?), SIZE.0, SIZE.1);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header()?;
    let rgb: Vec<u8> = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[r, g, b, _]| [r, g, b])
        .collect();
    writer.write_image_data(&rgb)?;
    writer.finish()?;
    println!("saved {}", output.display());
    Ok(())
}

/// Rows must need no padding, so the width has to be a multiple of 64.
fn read_back(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    extent: wgpu::Extent3d,
) -> Result<Vec<u8>> {
    let bytes_per_row = extent.width * 4;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("read back"),
        size: u64::from(bytes_per_row) * u64::from(extent.height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: None,
            },
        },
        extent,
    );
    queue.submit([encoder.finish()]);
    let (sender, receiver) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            // The receiver is only gone if this function has already returned.
            let _ = sender.send(result);
        });
    device.poll(wgpu::PollType::wait_indefinitely())?;
    receiver.recv()??;
    Ok(buffer.get_mapped_range(..)?.to_vec())
}

/// Gives the camera the arrows among the `--keys`. Where it ends up, if there are any.
fn press_arrows(args: &Args, content: &mut Content, rig: &mut Rig) -> Option<Camera> {
    let mut camera = None;
    for key in &args.keys {
        if let Some(arrow) = arrow(key.key) {
            // The first look sits the rig down.
            content.camera(rig, 0.0, Default::default());
            rig.press(arrow, key.modifiers.control);
            rig.release(arrow);
            camera = Some(content.camera(rig, 1.0, Default::default()));
        }
    }
    camera
}

/// Runs the train for `--time`, pressing the `--keys` and `--clicks` as it goes. Enter closes a
/// scenario's message, F2 saves, Tab asks to pass the signal ahead at danger, Control+Tab the one
/// behind, G throws the points ahead and T
/// works the doors.
fn run_for(args: &Args, content: &mut Content, rig: &mut Rig) {
    if args.keys.is_empty() && args.clicks.is_empty() && args.scenario.is_none() {
        content.advance(args.time);
        return;
    }
    const STEP: f64 = 1.0 / 30.0;
    let steps = (args.time / STEP).ceil() as usize;
    let mut down = vec![0u8; args.keys.len()];
    let mut clicked = vec![0u8; args.clicks.len()];
    for step in 0..steps {
        let now = step as f64 * STEP;
        // The key to couple is the route's, not the train's.
        let couples = args.keys.iter().zip(&down).any(|(key, down)| {
            let held = key.modifiers.control && key.modifiers.shift;
            *down == 0 && now >= key.start && held && key.key == KeyCode::KeyC
        });
        if couples && let Some(said) = content.route_mut().and_then(|route| route.couple()) {
            println!("{said}");
        }
        let goes_down = |wanted| {
            let mut pressed = args.keys.iter().zip(&down);
            pressed.any(|(key, down)| *down == 0 && now >= key.start && key.key == wanted)
        };
        let (closes, saves) = (goes_down(KeyCode::Enter), goes_down(KeyCode::F2));
        let (asks, throws) = (goes_down(KeyCode::Tab), goes_down(KeyCode::KeyG));
        let asks_behind = args.keys.iter().zip(&down).any(|(key, down)| {
            *down == 0 && now >= key.start && key.key == KeyCode::Tab && key.modifiers.control
        });
        let doors = args.keys.iter().zip(&down).any(|(key, down)| {
            let held = key.modifiers.control || key.modifiers.shift;
            *down == 0 && now >= key.start && !held && key.key == KeyCode::KeyT
        });
        if let Some(route) = content.route_mut() {
            if doors {
                route.toggle_doors();
            }
            if throws && let Some(said) = route.throw_points(false) {
                println!("{said}");
            }
            if asks {
                route.request_pass(asks_behind);
            }
            if closes {
                route.close_message();
            }
            if saves && let Err(error) = route.save(rig) {
                println!("not saved: {error}");
            }
        }
        if let Some(drive) = content.drive_mut() {
            for (key, down) in args.keys.iter().zip(&mut down) {
                if *down == 0 && now >= key.start {
                    *down = 1;
                    drive.key(key.key, key.modifiers);
                } else if *down == 1 && now >= key.start + key.hold {
                    *down = 2;
                    drive.key_up(key.key, key.modifiers);
                }
            }
        }
        for (click, down) in args.clicks.iter().zip(&mut clicked) {
            if *down == 0 && now >= click.start {
                *down = 1;
                let (width, height) = (SIZE.0 as f32, SIZE.1 as f32);
                let at = [click.at[0] / width, 1.0 - click.at[1] / height];
                let camera = content.camera(rig, 0.0, Default::default());
                let node = content.cab_node(&camera, at, width / height);
                let drive = content.drive_mut();
                let taken = drive.is_some_and(|drive| drive.cab_press(node.as_deref(), at));
                println!("{now:.1}s click on {node:?}, taken: {taken}");
            } else if *down == 1 && now >= click.start + click.hold {
                *down = 2;
                if let Some(drive) = content.drive_mut() {
                    drive.cab_release();
                }
            }
        }
        content.advance(STEP);
        if args.scenario.is_some() {
            // What the script asks of the camera is answered as it is moved, and the vehicles hear
            // when it comes in or goes.
            let camera = content.camera(rig, STEP, Default::default());
            if let Some(drive) = content.drive_mut() {
                drive.listen(&camera, rig.inside(drive.driver()));
            }
        }
        if step % 15 == 14
            && let Some(names) = std::env::var_os("WATCH")
            && let Some(drive) = content.drive_mut()
        {
            let controls = drive.controls();
            let line: Vec<_> = names
                .to_string_lossy()
                .split(',')
                .map(|name| {
                    format!(
                        "{name}={:?}->{:?}",
                        controls.value(name),
                        controls.target(name)
                    )
                })
                .collect();
            println!("{:.1}s {}", (step + 1) as f64 * STEP, line.join("  "));
        }
    }
}
