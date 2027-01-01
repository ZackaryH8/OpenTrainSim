use super::*;

#[test]
fn the_shader_is_valid() {
    let module = wgpu::naga::front::wgsl::parse_str(include_str!("../windscreen.wgsl")).unwrap();
    let mut validator = wgpu::naga::valid::Validator::new(
        wgpu::naga::valid::ValidationFlags::all(),
        wgpu::naga::valid::Capabilities::empty(),
    );
    validator.validate(&module).unwrap();
}

#[test]
fn glass_says_which_pane_it_is() {
    let panes = |names: &[&str]| names.iter().map(|name| pane_of(name)).collect::<Vec<_>>();
    assert_eq!(
        panes(&[
            "weatherglass_1",
            "WeatherGlass_02",
            "weatherglass_8",
            "weatherglass_3_b"
        ]),
        [Some(0), Some(1), Some(7), Some(2)]
    );
    // As the C library reads them: octal, hexadecimal and binary.
    assert_eq!(
        panes(&["weatherglass_010", "weatherglass_0x5", "weatherglass_0b11"]),
        [Some(7), Some(4), Some(2)]
    );
    let none = [
        "weatherglass_08",
        "weatherglass_0",
        "weatherglass_9",
        "weatherglass_",
        "weatherglass",
        "my_weatherglass_1",
        "windscreen_1",
    ];
    assert_eq!(panes(&none), [None; 7]);
}

#[test]
fn a_blade_sweeps_from_where_it_was() {
    let pane = |blades| GlassPane {
        mask: None,
        normals: None,
        landing: &[],
        blades,
    };
    let step = GlassStep {
        anew: false,
        cells: &[],
        before: &[],
        panes: Vec::new(),
        axes: Mat3::IDENTITY,
        air: Vec3::new(0.0, 0.0, -10.0),
        density: 1.0,
        evaporation: 0.0,
    };
    // One goes back, and the other starts again from its end: all between is wiped.
    let uniform = uniform(&step, &pane([[0.5, 0.25], [0.0, 1.0]]));
    let [a, b] = uniform.blades;
    assert!(a[0] < 0.25 && a[1] < 0.5 && a[2] == a[0]);
    assert!(b[0] == 0.0 && b[1] < 1.0 && b[2] == b[1]);
    assert_eq!(uniform.force, [0.0, -9.81, -4.0, 0.0]);
}

/// What the grid's shader is checked against: the same rules for one cell at a time.
mod rules {
    use super::*;

    pub type Cell = [f32; 3];

    pub struct Glass {
        pub side: usize,
        pub mask: Vec<[u8; 4]>,
        pub normals: Vec<[u8; 4]>,
    }

    impl Glass {
        fn texel(&self, of: &[[u8; 4]], x: i32, y: i32) -> [f32; 4] {
            let at = |place: i32| (place as usize * 2 + 1) * self.side / (2 * GRID as usize);
            of[at(y) * self.side + at(x)].map(|byte| f32::from(byte) / 255.0)
        }

        /// Of blade A or B.
        fn passed(&self, x: i32, y: i32, blade: usize) -> f32 {
            let texel = self.texel(&self.mask, x, y);
            1.0 - (texel[blade * 2] * 255.0 + texel[blade * 2 + 1] * 255.0 * 256.0) / 65534.0
        }
    }

    pub fn cell(
        glass: &Glass,
        uniform: &PaneUniform,
        water: &[Cell],
        landing: &[[u8; 2]],
        x: i32,
        y: i32,
    ) -> Cell {
        let index = |x: i32, y: i32| (y * GRID as i32 + x) as usize;
        let normal = glass.texel(&glass.normals, x, y);
        let wiped = (0..2).any(|blade| {
            let [least, most, ..] = uniform.blades[blade];
            (least..=most).contains(&glass.passed(x, y, blade))
        });
        if normal[3] < 1.0 || wiped {
            return [0.0, 0.5, 0.5];
        }
        let own = water[index(x, y)];
        let [fresh, random] = landing[index(x, y)].map(|byte| f32::from(byte) / 255.0);
        let mut velocity = [own[1] * 2.0 - 1.0, own[2] * 2.0 - 1.0];
        let leaves = velocity[0].hypot(velocity[1]).min(1.0);
        let mut mass = own[0] * (1.0 - leaves * 0.95) + (1.0 - fresh);
        velocity = velocity.map(|speed| speed * (1.0 - leaves));
        let mut liking = [0.0; 2];
        let offsets = [-1, 0, 1]
            .into_iter()
            .flat_map(|x| [-1, 0, 1].map(|y| (x, y)));
        for (right, down) in offsets.filter(|&offset| offset != (0, 0)) {
            let (x, y) = (x + right, y + down);
            if !(0..GRID as i32).contains(&x) || !(0..GRID as i32).contains(&y) {
                continue;
            }
            let other = water[index(x, y)];
            let its = [other[1] * 2.0 - 1.0, other[2] * 2.0 - 1.0];
            let apart = (right as f32 + its[0]).hypot(down as f32 + its[1]);
            let comes = 1.0 - apart.min(1.0);
            mass += comes * other[0] * 0.95;
            velocity[0] += comes * its[0];
            velocity[1] += comes * its[1];
            let likes = comes * (mass - other[0]).max(0.0) * 4.0 * 0.95;
            liking[0] += right as f32 * likes;
            liking[1] += down as f32 * likes;
            for blade in 0..2 {
                let [least, most, last, _] = uniform.blades[blade];
                let passed = glass.passed(x, y, blade);
                if passed > 0.0 && (passed - last).abs() < 0.001 {
                    mass += (0.1 * uniform.density).min(0.07) * random * (most - least);
                }
            }
        }
        let angle = random * std::f32::consts::PI * 2.0;
        liking[0] += 0.3 * angle.sin();
        liking[1] += 0.3 * angle.cos();
        let normal = Vec3::new(normal[0], normal[1], normal[2]) * 2.0 - 1.0;
        let axes = uniform.axes.map(|[x, y, z, _]| Vec3::new(x, y, z));
        let normal = Mat3::from_cols(axes[0], axes[1], axes[2]) * normal.normalize();
        let [x, y, z, _] = uniform.force;
        let force = Vec3::new(x, y, z) * mass;
        let slope = force - normal * force.dot(normal);
        let right = Vec3::Y.cross(normal).normalize_or_zero();
        let up = normal.cross(right).normalize_or_zero();
        let push = [right.dot(slope) + liking[0], -(up.dot(slope) + liking[1])];
        let least = if velocity[0].hypot(velocity[1]) > 0.2 {
            1.5
        } else {
            6.0
        };
        if push[0].hypot(push[1]) > least {
            velocity[0] += push[0] / mass;
            velocity[1] += push[1] / mass;
        } else {
            velocity = [0.0; 2];
        }
        let [x, y] = velocity.map(|speed| ((speed.clamp(-1.0, 1.0) + 0.5).floor() + 1.0) * 0.5);
        [(mass - uniform.evaporation).max(0.0), x, y]
    }
}

/// A half as the GPU stores it.
fn half(bits: u16) -> f32 {
    let (exponent, part) = (i32::from(bits >> 10 & 31), f32::from(bits & 1023) / 1024.0);
    let size = if exponent == 0 {
        part * 2.0_f32.powi(-14)
    } else {
        (1.0 + part) * 2.0_f32.powi(exponent - 15)
    };
    if bits >> 15 == 1 { -size } else { size }
}

fn read_back(
    (device, queue): (&wgpu::Device, &wgpu::Queue),
    mut encoder: wgpu::CommandEncoder,
    water: &wgpu::TextureView,
) -> Vec<rules::Cell> {
    let bytes = u64::from(GRID * GRID) * 8;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        water.texture().as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(GRID * 8),
                rows_per_image: None,
            },
        },
        water.texture().size(),
    );
    queue.submit([encoder.finish()]);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buffer.slice(..).get_mapped_range().unwrap().to_vec();
    let halves = data.as_chunks::<8>().0.iter();
    halves
        .map(|texel| [0, 2, 4].map(|at| half(u16::from_le_bytes([texel[at], texel[at + 1]]))))
        .collect()
}

async fn gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::default();
    let adapter = instance.request_adapter(&Default::default()).await.ok()?;
    let device = adapter.request_device(&wgpu::DeviceDescriptor {
        required_features: crate::REQUIRED_FEATURES,
        required_limits: adapter.limits(),
        ..Default::default()
    });
    device.await.ok()
}

/// Runs the water down a windscreen with a wiper on it. Needs a GPU, and passes without one.
#[test]
fn the_grid_follows_the_rules() {
    const SIDE: usize = 64;
    let Some((device, queue)) = pollster::block_on(gpu()) else {
        return;
    };
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let renderer = crate::Renderer::new(device.clone(), queue.clone(), format, 1);
    let uploader = renderer.uploader();
    // Glass that leans back, with a frame across it, and a blade that goes from left to right.
    let cells = || (0..SIDE * SIDE).map(|index| (index % SIDE, index / SIDE));
    let glass = rules::Glass {
        side: SIDE,
        mask: cells()
            .map(|(x, _)| {
                let time = (65535 - x * 65534 / SIDE) as u16;
                let [low, high] = time.to_le_bytes();
                [low, high, 255, 255]
            })
            .collect(),
        normals: cells()
            .map(|(x, y)| [140, 170, 245, if y == 40 && x < 50 { 254 } else { 255 }])
            .collect(),
    };
    let upload = |texels: &[[u8; 4]]| {
        let size = (SIDE as u32, SIDE as u32);
        let usage = wgpu::TextureUsages::COPY_DST;
        let texture = picture(&device, "test", size, MAP, usage);
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size.0 * 4),
            rows_per_image: None,
        };
        let bytes = bytemuck::cast_slice(texels);
        queue.write_texture(texture.as_image_copy(), bytes, layout, texture.size());
        GpuTexture(texture.create_view(&Default::default()).into())
    };
    let (mask, normals) = (upload(&glass.mask), upload(&glass.normals));
    let mut wet = WetGlass::new(&device, format);
    let mut number = 1_u32;
    let mut random = || {
        number = number.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        number >> 8
    };
    let mut water = vec![[0.0, 128.0 / 255.0, 128.0 / 255.0]; (GRID * GRID) as usize];
    let (mut wettest, mut ran) = (0.0_f32, 0);
    for round in 0..14 {
        let drop = |_| match random() {
            lands if lands % 40 == 0 => [(255 - random() % 188) as u8, 100],
            _ => [255, (random() % 255) as u8],
        };
        let landing: Vec<_> = (0..GRID * GRID).map(drop).collect();
        let places = (0..GRID * GRID).map(|index| [index % GRID, index / GRID]);
        let places = places.map(|at| at.map(|place| place as u16));
        let changes: Vec<_> = places.zip(landing.iter().copied()).collect();
        let at = |round: i32| round.max(0) as f32 / 20.0;
        let step = GlassStep {
            anew: round == 0,
            cells: &[],
            before: &[],
            panes: vec![GlassPane {
                mask: Some(&mask),
                normals: Some(&normals),
                landing: &changes,
                blades: [[at(round - 1), at(round)], [0.0; 2]],
            }],
            axes: Mat3::from_rotation_y(0.6),
            air: Vec3::new(3.0, 0.0, -12.0),
            density: 1.0,
            evaporation: 0.0003,
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        wet.step(uploader, &mut encoder, true, Some(&step));
        let moved = read_back((&device, &queue), encoder, &wet.pools[0]);
        let uniform = uniform(&step, &step.panes[0]);
        let mut wrong = 0;
        // Each round looks at other cells, as all of them take long.
        let some = moved.iter().enumerate().skip(round as usize % 5).step_by(5);
        for (index, found) in some {
            let (x, y) = (index as i32 % GRID as i32, index as i32 / GRID as i32);
            let wanted = rules::cell(&glass, &uniform, &water, &landing, x, y);
            let near = |(a, b): (&f32, &f32)| (a - b).abs() < 0.003;
            wrong += i32::from(!wanted.iter().zip(found).all(near));
            wettest = wettest.max(found[0]);
            ran += i32::from(found[2] == 1.0);
        }
        // Rounding may tip a few that are just about to move.
        assert!(wrong < 6, "{wrong} cells in round {round}");
        water = moved;
    }
    assert!(wettest > 0.7 && ran > 200, "{wettest} {ran}");
}
