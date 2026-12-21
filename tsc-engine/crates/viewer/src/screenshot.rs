use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use render::Renderer;

use crate::args::Args;
use crate::hud::{Hud, Viewpoint};
use crate::loader::{Content, Result, open_gpu};

const SIZE: (u32, u32) = (1280, 720);
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

pub fn run(args: &Args, output: &Path) -> Result<()> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let (_, device, queue) = pollster::block_on(open_gpu(&instance, None))?;
    let mut renderer = Renderer::new(device.clone(), queue.clone(), FORMAT);
    let (mut content, mut camera) = Content::load(args, &mut renderer)?;
    content.set_in_cab(args.cab);
    // `--time` runs the train too.
    content.advance(args.time);
    // The camera outside the train goes where the train went.
    if !args.cab
        && args.camera.is_none()
        && (args.loco.is_some() || args.consist.is_some())
        && let Some(followed) = content.chase(args.time, Default::default())
    {
        camera = followed;
    }
    if let Some(status) = content.status() {
        println!("{status}");
    }
    content.update(&mut renderer, &camera, true);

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
    // The window asks which train to start unless the command line said.
    if args.loco.is_none()
        && args.consist.is_none()
        && let Some(route) = content.route_mut()
    {
        let menu = crate::window::open_menu(route);
        let mut overlay = render::Overlay::new(&renderer);
        menu.draw(&mut overlay, SIZE);
        overlay.draw(&renderer, &view, SIZE);
    } else if let Some(situation) = content.situation()
        && let Some(route) = content.route_mut()
    {
        let mut overlay = render::Overlay::new(&renderer);
        let hud = Hud::load(route.game_folder(), &mut overlay, &renderer);
        let view_point = if args.cab {
            Viewpoint::Cab
        } else {
            Viewpoint::Chase
        };
        hud.draw(&mut overlay, SIZE, args.hud, view_point, &situation);
        overlay.draw(&renderer, &view, SIZE);
    }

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
