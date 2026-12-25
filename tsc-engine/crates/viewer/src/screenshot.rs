//! Draws one frame without a window and saves it as a picture.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use render::{Antialiasing, Renderer, most_samples};

use crate::args::Args;
use crate::camera::{View, base_fov};
use crate::dash;
use crate::hud::{Hud, Mode, Viewpoint};
use crate::loader::{Content, Result, open_gpu, start_rig};
use crate::ui::settings::Settings;
use crate::ui::{Screen, Ui};
use crate::window::arrow;

const SIZE: (u32, u32) = (1280, 720);
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

pub fn run(args: &Args, output: &Path) -> Result<()> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let (adapter, device, queue) = pollster::block_on(open_gpu(&instance, None))?;
    let mut renderer = Renderer::new(
        device.clone(),
        queue.clone(),
        FORMAT,
        most_samples(&adapter, &device, FORMAT),
    );
    if let Some(level) = args.antialiasing {
        renderer.set_antialiasing(Antialiasing::of_level(level));
    }
    let (mut content, mut camera) = Content::load(args, &mut renderer)?;
    camera.fov = base_fov(args.set_fov, SIZE);
    let mut rig = start_rig(args, camera, camera.fov);
    // `--time` runs the train too.
    run_for(args, &mut content);
    // A camera given on the command line stays exactly there.
    if args.camera.is_none() || args.view.is_some() {
        camera = content.camera(&mut rig, args.time, Default::default());
        // Arrows among the `--keys` go to the camera, each with time to finish what it starts.
        for key in &args.keys {
            if let Some(arrow) = arrow(key.key) {
                rig.press(arrow, key.modifiers.control);
                rig.release(arrow);
                camera = content.camera(&mut rig, 1.0, Default::default());
            }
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

    let extent = wgpu::Extent3d {
        width: SIZE.0,
        height: SIZE.1,
        depth_or_array_layers: 1,
    };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("screenshot"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = target.create_view(&Default::default());
    content.draw(&mut renderer, &view, SIZE, &camera, args.time);
    // The window asks what to drive unless the command line said.
    let screen = match args.ui.as_deref() {
        Some("pause") => Screen::Pause,
        Some("settings") => Screen::Settings,
        Some("controls") => Screen::Controls,
        Some("map") => Screen::Closed,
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
        && args.ui.is_none()
        && let Some(route) = content.route_mut()
    {
        route.draw_scenario(&mut overlay, &renderer, SIZE, args.hud != Mode::Off);
    }
    overlay.draw(&renderer, &view, SIZE);

    let pixels = read_back(&device, &queue, &target, extent)?;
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

/// Runs the train for `--time`, pressing the `--keys` as it goes.
fn run_for(args: &Args, content: &mut Content) {
    if args.keys.is_empty() {
        content.advance(args.time);
        return;
    }
    const STEP: f64 = 1.0 / 30.0;
    let steps = (args.time / STEP).ceil() as usize;
    let mut down = vec![0u8; args.keys.len()];
    for step in 0..steps {
        let now = step as f64 * STEP;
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
        content.advance(STEP);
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
