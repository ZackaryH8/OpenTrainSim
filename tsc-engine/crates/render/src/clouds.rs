//! The cloud layers of the open sky (spec: `tsc-spec/specs/silverlining-clouds.md`).
//!
//! They are drawn, without depth, into a picture half the size of the screen, which then goes over
//! the sky: soft clouds need no more, and their many boards would cost the most of a frame. Another
//! picture, drawn from where the sun is, holds their shadows.

use atmosphere::{Cloud, Habit};
use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3, Vec3};

pub(crate) use draw::{CloudPicture, CloudPipelines};
pub(crate) use shadow::CloudShadow;

mod draw;
mod phase;
mod shadow;

use crate::renderer::Renderer;

/// What a layer is made of.
#[derive(Clone, Copy)]
pub enum CloudArt<'a> {
    /// Heaps, with what their sort is like.
    Heaps(&'a [Cloud], Habit),
    /// Stratus, whose picture says how high it is.
    Deck(&'a assets::Texture),
    /// Cirrus or cirrocumulus, one picture across the whole layer.
    Veil(&'a assets::Texture),
}

/// How a layer looks now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CloudLook {
    /// Where the middle of its base is, metres east, up and north.
    pub place: DVec3,
    /// Metres.
    pub thickness: f32,
    /// How much of the sky it covers, 0 to 1.
    pub density: f32,
    pub alpha: f32,
    /// Towards the sun or the moon, and the light and the ambient light on clouds.
    pub towards: Vec3,
    pub light: [f32; 3],
    pub ambient: [f32; 3],
    /// How far the boards of heaps have turned, radians.
    pub spin: f32,
}

/// `Layer` in `clouds.wgsl`.
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct GpuLayer {
    place: [f32; 3],
    size: f32,
    to_light: [f32; 3],
    alpha: f32,
    light: [f32; 3],
    density: f32,
    ambient: [f32; 3],
    thickness: f32,
    albedo: f32,
    depth: f32,
    ambient_share: f32,
    gradient: f32,
    spin: f32,
    haze: f32,
    shadow: f32,
    squares: u32,
}

/// `Heap` in `clouds.wgsl`.
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct GpuHeap {
    place: [f32; 3],
    piece: f32,
    size: [f32; 3],
    _padding: f32,
}

/// One board.
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct GpuPiece {
    place: [f32; 3],
    /// A board with a negative scale turns backwards.
    turn_scale: [f32; 2],
    heap: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    Heaps,
    Deck,
    Veil,
}

/// A heap's boards in the layer's buffer.
struct Heap {
    place: DVec3,
    pieces: Vec<GpuPiece>,
    /// Where the first of its boards is.
    first: u32,
    /// From where they were last sorted; `None` if never.
    sorted_from: Option<Vec3>,
}

/// A layer of clouds on the GPU.
pub struct CloudLayer {
    form: Form,
    size: f64,
    habit: Option<Habit>,
    uniform: wgpu::Buffer,
    group: wgpu::BindGroup,
    pieces: wgpu::Buffer,
    heaps: Vec<Heap>,
    /// The heaps from the farthest to the nearest.
    order: Vec<u32>,
    /// Whether it throws a shadow.
    shades: bool,
}

/// The sides of the squares that decks and veils cover, metres.
const DECK: f64 = 200_000.0;
const VEIL: f64 = 50_000.0;

/// How much of a sheet is flat, as the library divides them.
const fn squares(form: Form) -> u32 {
    match form {
        Form::Heaps => 0,
        // Of the library's 128, half will do for the curve of the earth.
        Form::Deck => 64,
        Form::Veil => 10,
    }
}

/// How the view of a heap has to turn before its boards are sorted anew: the cosine of 5°.
const TURNED: f32 = 0.996_19;

impl CloudLayer {
    /// `None` if the GPU cannot take it.
    pub fn new(renderer: &Renderer, art: CloudArt) -> Option<Self> {
        let (form, size, habit) = match art {
            CloudArt::Heaps(_, habit) => (Form::Heaps, habit.layer, Some(habit)),
            CloudArt::Deck(_) => (Form::Deck, DECK, None),
            CloudArt::Veil(_) => (Form::Veil, VEIL, None),
        };
        let uploader = renderer.uploader();
        let (clouds, picture) = match art {
            CloudArt::Heaps(clouds, _) => (clouds, uploader.white.clone()),
            CloudArt::Deck(picture) | CloudArt::Veil(picture) => {
                (&[][..], uploader.texture(picture)?)
            }
        };
        let mut heaps = Vec::new();
        let mut gpu_heaps = Vec::new();
        let mut first = 0;
        for (number, cloud) in (0..).zip(clouds) {
            let pieces: Vec<_> = cloud
                .pieces
                .iter()
                .zip([1.0, -1.0].into_iter().cycle())
                .map(|(piece, way)| GpuPiece {
                    place: piece.place.as_vec3().to_array(),
                    turn_scale: [piece.turn as f32, piece.scale as f32 * way],
                    heap: number,
                })
                .collect();
            gpu_heaps.push(GpuHeap {
                place: cloud.place.as_vec3().to_array(),
                piece: cloud.piece as f32,
                size: cloud.size.as_vec3().to_array(),
                _padding: 0.0,
            });
            let count = pieces.len() as u32;
            heaps.push(Heap {
                place: cloud.place,
                pieces,
                first,
                sorted_from: None,
            });
            first += count;
        }
        gpu_heaps.resize(gpu_heaps.len().max(1), GpuHeap::zeroed());
        let all: Vec<_> = heaps
            .iter()
            .flat_map(|heap| &heap.pieces)
            .copied()
            .collect();
        let usage = wgpu::BufferUsages::VERTEX;
        let pieces = uploader.buffer("cloud boards", bytemuck::cast_slice(&all), usage)?;
        let usage = wgpu::BufferUsages::STORAGE;
        let of_heaps = uploader.buffer("clouds", bytemuck::cast_slice(&gpu_heaps), usage)?;
        let uniform = renderer.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("cloud layer"),
            size: size_of::<GpuLayer>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group =
            renderer
                .cloud_pipelines()
                .bind(renderer.device(), &uniform, &of_heaps, &picture);
        Some(Self {
            form,
            size,
            habit,
            uniform,
            group,
            pieces,
            order: (0..heaps.len() as u32).collect(),
            heaps,
            // The library leaves cirrus out.
            shades: form != Form::Veil,
        })
    }

    /// Takes how it looks in the next frame, seen from `eye`.
    pub fn update(&mut self, renderer: &Renderer, look: &CloudLook, eye: DVec3) {
        let queue = renderer.queue();
        // The layer repeats, so the one near the camera stands for all and keeps its numbers small.
        let near = |place: f64, eye: f64| eye + from_middle(place - eye, self.size);
        let place = match self.form {
            Form::Heaps => DVec3::new(
                near(look.place.x, eye.x),
                look.place.y,
                near(look.place.z, eye.z),
            ),
            Form::Deck | Form::Veil => look.place,
        };
        let habit = self.habit;
        let of = |part: fn(&Habit) -> f64| habit.as_ref().map_or(0.0, part) as f32;
        queue.write_buffer(
            &self.uniform,
            0,
            bytemuck::bytes_of(&GpuLayer {
                place: place.as_vec3().to_array(),
                size: self.size as f32,
                to_light: look.towards.normalize_or(Vec3::Y).to_array(),
                alpha: look.alpha,
                light: look.light,
                density: look.density,
                ambient: look.ambient,
                thickness: look.thickness.max(1.0),
                albedo: of(|habit| habit.albedo),
                depth: of(|habit| habit.depth),
                ambient_share: of(|habit| habit.ambient),
                gradient: of(|habit| habit.gradient),
                spin: look.spin,
                haze: haze(self.form, eye.y),
                shadow: shadow_light(look.towards),
                squares: squares(self.form),
            }),
        );
        self.sort(queue, place, eye);
    }

    /// From `eye` to a place in the layer, or to the nearest of those it repeats at.
    fn seen_from(&self, place: DVec3, eye: DVec3) -> Vec3 {
        let off = place - eye;
        let across = DVec2::new(off.x, off.z).map(|part| from_middle(part, self.size));
        DVec3::new(across.x, off.y, across.y).as_vec3()
    }

    /// Puts the farthest first: the heaps, and the boards of those whose view has turned most.
    fn sort(&mut self, queue: &wgpu::Queue, place: DVec3, eye: DVec3) {
        let views: Vec<Vec3> = self
            .heaps
            .iter()
            .map(|heap| self.seen_from(place + heap.place, eye))
            .collect();
        self.order.sort_by(|a, b| {
            let distance = |number: &u32| views[*number as usize].length_squared();
            distance(b).total_cmp(&distance(a))
        });
        for (heap, view) in self.heaps.iter_mut().zip(&views) {
            let from = view.normalize_or(Vec3::Y);
            if heap.sorted_from.is_some_and(|last| last.dot(from) > TURNED) {
                continue;
            }
            heap.sorted_from = Some(from);
            let along = |piece: &GpuPiece| Vec3::from(piece.place).dot(from);
            heap.pieces.sort_by(|a, b| along(b).total_cmp(&along(a)));
            let start = u64::from(heap.first) * size_of::<GpuPiece>() as u64;
            queue.write_buffer(&self.pieces, start, bytemuck::cast_slice(&heap.pieces));
        }
    }
}

/// `off` in a layer that repeats every `size`, from half of it below to half above nothing.
fn from_middle(off: f64, size: f64) -> f64 {
    off - size * (off / size).round()
}

/// How much thicker the air gets for each metre, at this height.
fn haze(form: Form, height: f64) -> f32 {
    /// Metres that the library can be seen through, and `cirrus-fog-density`.
    const CLEAR: f64 = 20_000.0;
    const VEILED: f32 = 0.000_01;
    match form {
        Form::Veil => VEILED,
        Form::Heaps | Form::Deck => {
            ((-height.max(0.0) / atmosphere::SCALE_HEIGHT).exp() / CLEAR) as f32
        }
    }
}

/// How light the shadows are: they fade as the sun gets low.
fn shadow_light(towards: Vec3) -> f32 {
    /// `shadow-sun-height-cutoff`.
    const LOW: f32 = 0.1;
    (1.0 - towards.normalize_or_zero().y / LOW).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_repeats_round_the_camera() {
        assert_eq!(from_middle(16_000.0, 30_000.0), -14_000.0);
        assert_eq!(from_middle(-61_000.0, 30_000.0), -1000.0);
        assert_eq!(from_middle(10.0, 30_000.0), 10.0);
    }

    #[test]
    fn a_low_sun_throws_light_shadows() {
        assert_eq!(shadow_light(Vec3::Y), 0.0);
        assert_eq!(shadow_light(Vec3::X), 1.0);
        let low = Vec3::new(1.0, 0.05, 0.0);
        assert!((shadow_light(low) - 0.5).abs() < 0.01);
    }
}
