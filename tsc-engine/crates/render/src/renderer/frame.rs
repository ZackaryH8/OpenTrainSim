//! Planning a frame: which batches draw with which matrices, and the bind groups and buffers it needs.

use std::ops::Range;

use super::still::Standing;
use super::*;

/// What to draw and in which order.
pub(super) struct Plan<'a> {
    pub calls: Vec<Call<'a>>,
    /// How many of the calls are for solid surfaces, which come first.
    pub solid: usize,
    /// How many are for those and what lies on the ground.
    pub over_ground: usize,
    /// Where the glass begins that shows what is behind it.
    pub glass: usize,
    pub instances: Vec<Instance>,
    /// The matrices of the bones of what is skinned: see [`Instance::extra`].
    pub bones: Vec<Mat4>,
    /// See `lamp_list` in `frame.wgsl`.
    pub lamp_list: Vec<u32>,
}

/// A copy of a model: how near it comes to the camera, where it is, its nodes and its palettes.
type Copy<'a> = (f32, Mat4, Option<&'a NodePose>, [u8; 2]);

/// From how many placements on they are placed by several threads.
const SHARED_FROM: usize = 40_000;

/// The copies of each batch that can be seen, of those in `among`. Many of them are looked at
/// side by side.
fn places<'a>(
    view: &View,
    batches: &[Batch<'a>],
    among: &[(usize, Range<usize>)],
) -> Vec<(&'a GpuModel, Vec<Copy<'a>>)> {
    let place = |batch: &Batch<'a>, from: usize, to: usize| -> Vec<Copy<'a>> {
        let copies = batch.placements[from..to].iter().zip(from..);
        let copies = copies.filter_map(|(placement, index)| {
            let pose = batch.poses.get(index).copied().flatten();
            let (distance, place) = batch.model.place(placement, view)?;
            Some((distance, place, pose, placement.palettes))
        });
        copies.collect()
    };
    let total: usize = among.iter().map(|(_, copies)| copies.len()).sum();
    let mut near: Vec<_> = batches.iter().map(|b| (b.model, Vec::new())).collect();
    let threads = if total < SHARED_FROM {
        1
    } else {
        std::thread::available_parallelism().map_or(1, |count| count.get().min(8))
    };
    if threads == 1 {
        for (number, copies) in among {
            let found = place(&batches[*number], copies.start, copies.end);
            near[*number].1.extend(found);
        }
        return near;
    }
    // Pieces of at most this many, each thread taking every `threads`th, so that they have
    // about as much to do.
    let size = total.div_ceil(threads * 8);
    let pieces: Vec<(usize, usize, usize)> = among
        .iter()
        .flat_map(|(number, copies)| {
            let end = copies.end;
            (copies.start..end)
                .step_by(size)
                .map(move |from| (*number, from, end.min(from + size)))
        })
        .collect();
    let mut placed: Vec<Vec<Copy<'a>>> = pieces.iter().map(|_| Vec::new()).collect();
    std::thread::scope(|scope| {
        let (pieces, place) = (&pieces, &place);
        let workers: Vec<_> = (0..threads)
            .map(|first| {
                scope.spawn(move || {
                    let mine = pieces.iter().enumerate().skip(first).step_by(threads);
                    mine.map(|(at, &(number, from, to))| (at, place(&batches[number], from, to)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for worker in workers {
            match worker.join() {
                Ok(found) => found
                    .into_iter()
                    .for_each(|(at, copies)| placed[at] = copies),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
    });
    for (&(number, ..), copies) in pieces.iter().zip(placed) {
        near[number].1.extend(copies);
    }
    near
}

/// Decides what to draw. `lamps` are the ones that are lit.
pub(super) fn plan<'a>(
    view: &View,
    batches: &[Batch<'a>],
    (stills, groves): (Option<&'a Stills>, &[&'a Grove]),
    night: bool,
    lamps: &[GpuLamp],
) -> Plan<'a> {
    let (mut calls, mut instances) = (Vec::new(), Vec::new());
    let lamp_list = clusters::lamp_list(view, lamps);
    let is_faded = |copy: &Copy| copy.2.is_some_and(|pose| pose.opacity() < 1.0);
    let standing = Standing::new(view, batches, stills, night);
    let mut near = places(view, batches, &standing.apart);
    near.retain(|(_, places)| !places.is_empty());
    // What is near hides what is behind it, so that is not worked out in vain.
    for (_, places) in &mut near {
        places.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    near.sort_by(|a, b| a.1[0].0.total_cmp(&b.1[0].0));
    let mut bones = Vec::new();
    // A draw in one copy, if it shows.
    let mut instance = |model: &GpuModel, draw: &GpuDraw, (_, place, pose, palettes): &Copy| {
        if !model.shows(draw, place, view, *pose, night) {
            return None;
        }
        let matrix = place * model.nodes().node_matrix(draw.node, *pose);
        let first_bone = bones.len();
        let (centre, radius) = if draw.bones.is_empty() {
            draw.sphere(&matrix)
        } else {
            pose_bones(&draw.bones, model.nodes(), *pose, place, &mut bones)
        };
        if !view.sees(centre, radius) {
            bones.truncate(first_bone);
            return None;
        }
        let lamplit = lamps.iter().any(|lamp| lamp.reaches(centre, radius));
        let gone = 1.0 - pose.map_or(1.0, NodePose::opacity);
        Some(Instance::new(
            &matrix,
            lamplit,
            gone,
            first_bone as u32,
            *palettes,
        ))
    };

    // Copies of a model share a draw call, except where they have to be sorted.
    let mut shared = |wanted: &dyn Fn(&GpuDraw) -> bool,
                      calls: &mut Vec<Call<'a>>,
                      instances: &mut Vec<Instance>| {
        for &(model, ref places) in &near {
            for draw in model.draws.iter().filter(|draw| wanted(draw)) {
                let first = instances.len() as u32;
                let whole = places.iter().filter(|copy| !is_faded(copy));
                instances.extend(whole.filter_map(|copy| instance(model, draw, copy)));
                let drawn = first..instances.len() as u32;
                if !drawn.is_empty() {
                    calls.push(Call {
                        model,
                        draw,
                        key: draw.key,
                        instances: drawn,
                        still: None,
                    });
                }
            }
        }
    };
    // Unlit surfaces leave a mark for the decals. They come after the lit ones, which then have
    // none to take away, as marking every pixel costs a lot.
    let marks = |draw: &GpuDraw| draw.key.mark == Mark::SetUnlit;
    let solid = |draw: &GpuDraw| draw.stage == Stage::Solid;
    for marking in [false, true] {
        let wanted = |draw: &GpuDraw| solid(draw) && marks(draw) == marking;
        shared(&wanted, &mut calls, &mut instances);
        standing.add_calls(&wanted, &mut calls);
        grove::add_calls(groves, view, night, &wanted, &mut calls);
    }
    let solid = calls.len();
    shared(
        &|draw| draw.stage == Stage::Decal,
        &mut calls,
        &mut instances,
    );
    let over_ground = calls.len();
    // They are not put in order with anything else, as one call has all of them.
    let later = |draw: &GpuDraw| !matches!(draw.stage, Stage::Solid);
    grove::add_calls(groves, view, night, &later, &mut calls);
    let mut wires = Vec::new();
    shared(
        &|draw| draw.stage == Stage::Wire,
        &mut wires,
        &mut instances,
    );

    let (mut sorted, mut panes) = (Vec::new(), Vec::new());
    for &(model, ref places) in &near {
        for draw in &model.draws {
            // What is partly faded shows what is behind it, so it is sorted whatever it is.
            let glass = draw.stage == Stage::Glass;
            let sorts = |copy: &&Copy| glass || draw.stage == Stage::Sorted || is_faded(copy);
            for copy in places.iter().filter(sorts) {
                if let Some(instance) = instance(model, draw, copy) {
                    let key = PipelineKey {
                        faded: is_faded(copy),
                        ..draw.key
                    };
                    let away = model.sort_distance(draw, &copy.1);
                    let list = if glass { &mut panes } else { &mut sorted };
                    list.push((away, model, draw, key, instance));
                }
            }
        }
    }
    // Stable, so that draws at the same distance keep the model's order.
    sorted.sort_by(|a, b| b.0.total_cmp(&a.0));
    panes.sort_by(|a, b| b.0.total_cmp(&a.0));
    // Wires leave no depth, so what does, like a fence, has to come before them or it would cover
    // the wires in front of it. Glass nearer than that goes over them.
    let writes = |entry: &(f32, &GpuModel, &GpuDraw, PipelineKey, Instance)| entry.3.depth_write;
    let before_wires = sorted.iter().rposition(writes).map_or(0, |last| last + 1);
    let glass = calls.len() + sorted.len() + wires.len();
    let (sorts, lasts) = (sorted.len(), sorted.into_iter().chain(panes));
    for (number, (_, model, draw, key, instance)) in lasts.enumerate() {
        if number == before_wires || number == sorts {
            calls.append(&mut wires);
        }
        let index = instances.len() as u32;
        instances.push(instance);
        calls.push(Call {
            model,
            draw,
            key,
            instances: index..index + 1,
            still: None,
        });
    }
    calls.append(&mut wires);
    Plan {
        calls,
        solid,
        over_ground,
        glass,
        instances,
        bones,
        lamp_list,
    }
}

pub(super) fn frame_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    [reflection, cloud_shadow]: [&wgpu::TextureView; 2],
    [lamp_list, bones]: [&wgpu::Buffer; 2],
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("frame"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(reflection),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: lamp_list.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: bones.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(cloud_shadow),
            },
        ],
    })
}

pub(super) fn pad([x, y, z]: [f32; 3]) -> [f32; 4] {
    [x, y, z, 0.0]
}

pub(super) fn lamp_list_buffer(device: &wgpu::Device, numbers: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("lamp list"),
        size: (numbers * size_of::<u32>()) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

pub(super) fn bone_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("bones"),
        size: (count * size_of::<Mat4>()) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

pub(super) fn instance_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("instances"),
        size: (count * size_of::<Instance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
