//! Copies of models that never move, like the trees of a forest. Their matrices go on the GPU once,
//! in groups of neighbours, and a frame only decides which groups to draw.

use std::ops::Range;
use std::sync::Arc;

use glam::{DVec3, Mat4};

use super::{Batch, Call, Instance};
use crate::camera::View;
use crate::model::{GpuDraw, GpuModel, Placement, Stage, stretch};
use crate::renderer::Uploader;

/// Fewer copies of a model than this are not worth it.
const FEWEST: usize = 256;
/// The side of the square on the ground whose copies are one group, in metres.
const SIDE: f64 = 128.0;
/// Which draws of a model a group shows is kept in this many bits.
const MOST_DRAWS: usize = u64::BITS as usize;
/// Metres that rounding may move something by, and more.
const SLACK: f32 = 0.1;

/// The copies that stay where they are, of the models in a list.
pub struct Stills {
    /// What the matrices are relative to.
    pub(super) origin: DVec3,
    /// The matrices of all of them, as [`Instance`]s.
    pub(super) copies: wgpu::Buffer,
    /// By the number of the model; `None` where its copies are placed anew for each frame.
    models: Vec<Option<Still>>,
}

/// The copies of one model.
struct Still {
    /// The nodes that something hangs from, each with a matrix for every copy.
    nodes: Vec<Option<usize>>,
    /// Where those are in the buffer: all copies of the first node, then all of the next.
    first: usize,
    count: usize,
    groups: Vec<Group>,
}

/// Copies that stand close to each other.
struct Group {
    /// Which of the model's placements.
    copies: Range<usize>,
    /// A sphere around their origins.
    centre: DVec3,
    radius: f32,
    /// The most that one of them is enlarged.
    stretch: f32,
}

/// How a group shows in a frame.
enum Shown {
    Not,
    /// All copies alike: a bit for each draw of the model that shows.
    Alike(u64),
    /// Each copy has to be looked at.
    Apart,
}

impl Stills {
    /// Puts the copies of the `models` on the GPU that `rests` allows, by their number. Those must
    /// always be drawn as the model has them. Sorts their placements. `None` if there are none, or
    /// no room.
    pub fn new(
        uploader: &Uploader,
        models: &mut [(Arc<GpuModel>, Vec<Placement>)],
        rests: impl Fn(usize) -> bool,
    ) -> Option<Self> {
        let fits = |(number, (model, placements)): (usize, &(Arc<GpuModel>, Vec<Placement>))| {
            placements.len() >= FEWEST
                && model.draws.len() <= MOST_DRAWS
                // Others are put in order by their distance.
                && model.draws.iter().all(|draw| draw.stage == Stage::Solid)
                // The bones of the skinned ones are only there for a frame.
                && model.draws.iter().all(|draw| draw.bones.is_empty())
                && placements.iter().all(|placement| placement.position.is_finite())
                && rests(number)
        };
        let chosen: Vec<bool> = models.iter().enumerate().map(fits).collect();
        let used = models.iter().zip(&chosen).filter(|(_, chosen)| **chosen);
        let placements = used.flat_map(|((_, placements), _)| placements);
        let origin = middle(placements.map(|placement| placement.position).collect())?;

        let mut instances = Vec::new();
        let stills = models.iter_mut().zip(&chosen);
        let stills = stills
            .map(|((model, placements), chosen)| {
                chosen.then(|| Still::new(model, placements, origin, &mut instances))
            })
            .collect();
        let bytes: &[u8] = bytemuck::cast_slice(&instances);
        // Seen very far, there may be more than one buffer can hold.
        if bytes.len() as u64 > uploader.device().limits().max_buffer_size {
            return None;
        }
        let copies = uploader.buffer("still copies", bytes, wgpu::BufferUsages::VERTEX)?;
        Some(Self {
            origin,
            copies,
            models: stills,
        })
    }

    fn of(&self, number: usize) -> Option<&Still> {
        self.models.get(number)?.as_ref()
    }
}

impl Still {
    fn new(
        model: &GpuModel,
        placements: &mut [Placement],
        origin: DVec3,
        instances: &mut Vec<Instance>,
    ) -> Self {
        let mut nodes: Vec<Option<usize>> = Vec::new();
        for draw in &model.draws {
            if !nodes.contains(&draw.node) {
                nodes.push(draw.node);
            }
        }
        let groups = group(placements, origin);
        let first = instances.len();
        for &node in &nodes {
            let node = model.nodes().node_matrix(node, None);
            instances.extend(placements.iter().map(|placement| {
                let offset = (placement.position - origin).as_vec3();
                let place = Mat4::from_mat3_translation(placement.axes, offset);
                Instance::still(&(place * node))
            }));
        }
        Self {
            nodes,
            first,
            count: placements.len(),
            groups,
        }
    }

    /// Where the matrices of some copies are for one draw.
    fn instances(&self, draw: &GpuDraw, copies: &Range<usize>) -> Option<Range<u32>> {
        let node = self.nodes.iter().position(|&node| node == draw.node)?;
        let first = self.first + node * self.count;
        Some((first + copies.start) as u32..(first + copies.end) as u32)
    }
}

/// A place in the middle of others, wherever a few lost ones are. Half of them are on each side.
fn middle(mut places: Vec<DVec3>) -> Option<DVec3> {
    let half = places.len() / 2;
    let mut middle = DVec3::ZERO;
    for axis in 0..3 {
        if places.is_empty() {
            return None;
        }
        let (_, place, _) = places.select_nth_unstable_by(half, |a, b| a[axis].total_cmp(&b[axis]));
        middle[axis] = place[axis];
    }
    Some(middle)
}

/// Sorts placements so that those in the same square follow each other, and squares near each other
/// are mostly near in the list. Returns the squares.
fn group(placements: &mut [Placement], origin: DVec3) -> Vec<Group> {
    let square = |placement: &Placement| {
        let offset = (placement.position - origin) / SIDE;
        // Counted from far outside the world, so that none is negative.
        let [x, z] = [offset.x, offset.z].map(|at| (at.floor() as i32).wrapping_sub(i32::MIN));
        interleave(x.cast_unsigned()) | interleave(z.cast_unsigned()) << 1
    };
    placements.sort_by_cached_key(square);
    let mut start = 0;
    let squares = placements.chunk_by(|a, b| square(a) == square(b));
    squares
        .map(|copies| {
            let places = copies.iter().map(|copy| copy.position);
            let low = places.clone().fold(DVec3::INFINITY, DVec3::min);
            let high = places.fold(DVec3::NEG_INFINITY, DVec3::max);
            let stretches = copies
                .iter()
                .map(|copy| stretch(&Mat4::from_mat3(copy.axes)));
            let from = start;
            start += copies.len();
            Group {
                copies: from..start,
                centre: (low + high) / 2.0,
                radius: ((high - low).length() / 2.0) as f32,
                stretch: stretches.fold(0.0, f32::max),
            }
        })
        .collect()
}

/// Puts a zero bit before every bit.
fn interleave(number: u32) -> u64 {
    let mut spread = u64::from(number);
    for (shift, mask) in [
        (16, 0x0000_ffff_0000_ffff),
        (8, 0x00ff_00ff_00ff_00ff),
        (4, 0x0f0f_0f0f_0f0f_0f0f),
        (2, 0x3333_3333_3333_3333),
        (1, 0x5555_5555_5555_5555),
    ] {
        spread = (spread | spread << shift) & mask;
    }
    spread
}

impl Group {
    fn shown(&self, model: &GpuModel, reach: f32, view: &View, night: bool) -> Shown {
        let centre = (self.centre - view.eye).as_vec3();
        let around = self.radius + reach * self.stretch + SLACK;
        if !view.sees(centre, around) {
            return Shown::Not;
        }
        let (mut alike, mut apart) = (0, false);
        for (number, draw) in model.draws.iter().enumerate() {
            let depths = |point: glam::Vec3| {
                let spare = self.radius + point.length() * self.stretch + SLACK;
                [-spare, spare].map(|spare| centre.dot(view.ahead) + spare)
            };
            match model.shows_between(draw, view, night, depths) {
                Some(true) => alike |= 1 << number,
                Some(false) => {}
                None => apart = true,
            }
        }
        match (apart, alike) {
            (true, _) => Shown::Apart,
            (false, 0) => Shown::Not,
            (false, alike) => Shown::Alike(alike),
        }
    }
}

/// A group whose copies show alike, and the draws of the model that it shows.
type Alike<'a> = (&'a Range<usize>, u64);

/// The still copies that show in a frame.
pub(super) struct Standing<'a> {
    alike: Vec<(&'a GpuModel, &'a Still, Vec<Alike<'a>>)>,
    /// The copies that have to be looked at one by one, by the number of the batch. Those of the
    /// batches without still copies are among them.
    pub apart: Vec<(usize, Range<usize>)>,
}

impl<'a> Standing<'a> {
    /// `stills` are those of the first batches.
    pub fn new(
        view: &View,
        batches: &[Batch<'a>],
        stills: Option<&'a Stills>,
        night: bool,
    ) -> Self {
        let (mut alike, mut apart) = (Vec::new(), Vec::new());
        for (number, batch) in batches.iter().enumerate() {
            let still = stills.and_then(|stills| stills.of(number));
            // Poses move, hide or fade copies, which these cannot.
            let rests = |still: &&Still| {
                still.count == batch.placements.len() && batch.poses.iter().all(Option::is_none)
            };
            let Some(still) = still.filter(rests) else {
                apart.push((number, 0..batch.placements.len()));
                continue;
            };
            let reach = batch.model.full_reach();
            let mut groups = Vec::new();
            for group in &still.groups {
                match group.shown(batch.model, reach, view, night) {
                    Shown::Not => {}
                    Shown::Alike(draws) => groups.push((&group.copies, draws)),
                    Shown::Apart => apart.push((number, group.copies.clone())),
                }
            }
            if !groups.is_empty() {
                alike.push((batch.model, still, groups));
            }
        }
        Self { alike, apart }
    }

    /// Adds the calls for the draws that are `wanted`. Groups that follow each other share one.
    pub fn add_calls(&self, wanted: &dyn Fn(&GpuDraw) -> bool, calls: &mut Vec<Call<'a>>) {
        for (model, still, groups) in &self.alike {
            let draws = model.draws.iter().enumerate();
            for (number, draw) in draws.filter(|(_, draw)| wanted(draw)) {
                let shown = groups.iter().filter(|(_, draws)| draws >> number & 1 == 1);
                let ranges = shown.filter_map(|(copies, _)| still.instances(draw, copies));
                let mut last: Option<Range<u32>> = None;
                for range in ranges {
                    match &mut last {
                        Some(last) if last.end == range.start => last.end = range.end,
                        _ => {
                            let done = last.replace(range);
                            calls.extend(done.map(|done| Call::still(model, draw, done)));
                        }
                    }
                }
                calls.extend(last.map(|last| Call::still(model, draw, last)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::Mat3;

    use super::*;

    #[test]
    fn neighbours_end_up_in_one_group() {
        let at = |x: f64, z: f64, size: f32| Placement {
            position: DVec3::new(x, 5.0, z),
            axes: Mat3::IDENTITY * size,
        };
        let mut placements = vec![
            at(10.0, 10.0, 1.0),
            at(-800.0, 10.0, 1.0),
            at(30.0, 10.0, 2.0),
            at(300.0, 10.0, 1.0),
            at(-790.0, 10.0, 1.0),
        ];
        let groups = group(&mut placements, DVec3::ZERO);
        let ranges: Vec<_> = groups.iter().map(|group| group.copies.clone()).collect();
        assert_eq!(ranges, [0..2, 2..4, 4..5]);
        for group in &groups {
            for placement in &placements[group.copies.clone()] {
                let away = placement.position.distance(group.centre) as f32;
                assert!(away <= group.radius + 1e-3);
            }
        }
        let own = groups.iter().find(|group| group.centre.x == 20.0).unwrap();
        assert!((own.stretch - 2.0).abs() < 1e-6 && (own.radius - 10.0).abs() < 1e-6);
    }

    #[test]
    fn lost_copies_do_not_move_the_middle() {
        let [near, far] = [DVec3::new(30_000.0, 60.0, 35_000.0), DVec3::splat(-1e21)];
        let places = vec![near, far, near + 10.0, near + 20.0, near + 30.0];
        assert_eq!(middle(places), Some(near + 10.0));
        assert_eq!(middle(Vec::new()), None);
    }

    #[test]
    fn bits_are_spread() {
        assert_eq!(interleave(0b1011), 0b100_0101);
        assert_eq!(interleave(u32::MAX), 0x5555_5555_5555_5555);
    }
}
