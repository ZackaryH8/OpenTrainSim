//! Heaped clouds: which ones a layer holds, and the pieces each is made of.

mod growth;

use std::f64::consts::PI;

use glam::{DVec2, DVec3};

use crate::Random;
use growth::Block;

/// How much wider a cloud counts than the spread of its pieces, in piece sizes.
#[expect(clippy::approx_constant, reason = "the library's own value")]
const MARGIN: f64 = 1.4142 * 4.0;
/// How often a place is tried before a cloud may touch another.
const TRIES: usize = 20;
/// How far a layer may fall short of the cover it is to have.
const SHORTFALL: f64 = 0.05;
/// How many more times clouds are added to a layer that falls short.
const EXTRA_RUNS: usize = 1;
/// How much the sizes of a cloud's boards vary.
const VARIATION: f64 = 0.2;

/// The sorts of heaped cloud.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Heap {
    /// Small, flat ones.
    Mediocris,
    /// Large, towering ones.
    Congestus,
}

/// What the library's settings say about a sort of cloud. Lengths are in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Habit {
    /// The side of the square that the layer repeats over.
    pub layer: f64,
    /// The size of a piece.
    pub piece: f64,
    /// How much of the light a piece gives on.
    pub albedo: f64,
    /// The optical depth of a metre of cloud.
    pub depth: f64,
    /// How much of the light from around reaches a piece.
    pub ambient: f64,
    /// How much brighter the top of a board is than its middle.
    pub gradient: f64,
    /// The chance that a piece goes, at the edge of a cloud.
    extinction: f64,
    transition: f64,
    vapour: f64,
    first_vapour: f64,
    steps: usize,
    /// How much of its width a cloud keeps clear of others.
    distance: f64,
    smallest: f64,
    largest: f64,
    /// How much taller a cloud is than wide, for the largest.
    tallness: f64,
    /// The speed that the cloud rises with, in m/s, for those that the wind leans.
    updraught: Option<f64>,
}

/// The optical depth of a metre of droplets `radius` metres across and `number` to the cm³.
const fn depth(radius: f64, number: f64) -> f64 {
    PI * radius * radius * number * 1e6
}

impl Heap {
    /// The library's settings for this sort.
    pub const fn habit(self) -> Habit {
        match self {
            Self::Mediocris => Habit {
                layer: 20_000.0,
                piece: 80.0,
                albedo: 0.88,
                depth: depth(5e-6, 1200.0),
                ambient: 0.7,
                gradient: 0.05,
                extinction: 0.05,
                transition: 0.001,
                vapour: 0.06,
                first_vapour: 0.3,
                steps: 10,
                distance: 0.8,
                smallest: 500.0,
                largest: 2000.0,
                tallness: 0.8,
                updraught: None,
            },
            Self::Congestus => Habit {
                layer: 30_000.0,
                piece: 300.0,
                albedo: 0.9,
                depth: depth(4e-6, 350.0),
                ambient: 0.8,
                gradient: 0.13,
                extinction: 0.1,
                transition: 0.001,
                vapour: 0.06,
                first_vapour: 0.3,
                steps: 30,
                distance: 0.57,
                smallest: 500.0,
                largest: 5000.0,
                tallness: 0.5,
                updraught: Some(15.0),
            },
        }
    }
}

/// A piece of a cloud, drawn as one board facing the camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    /// Its place from the cloud's own, in metres (x east, y up, z north).
    pub place: DVec3,
    /// How far its board is turned, in radians.
    pub turn: f64,
    /// How much larger its board is than the size of a piece, 0.8–1.2.
    pub scale: f64,
}

/// One cloud of a layer.
#[derive(Debug, Clone, PartialEq)]
pub struct Cloud {
    /// Its place from the middle of the layer's base, in metres (x east, y up, z north).
    pub place: DVec3,
    /// Its width, height and depth, in metres.
    pub size: DVec3,
    /// The size of its pieces, in metres.
    pub piece: f64,
    /// Its pieces.
    pub pieces: Vec<Piece>,
}

/// A layer that clouds are added to.
struct Field {
    habit: Habit,
    thickness: f64,
    wind: DVec2,
    clouds: Vec<Cloud>,
    cover: Cover,
}

/// Makes the clouds of a layer `thickness` metres thick that covers `density` of the sky.
///
/// `wind` is where the wind leans them, in m/s (x east, y north).
pub fn clouds(
    heap: Heap,
    thickness: f64,
    density: f64,
    wind: DVec2,
    random: &mut Random,
) -> Vec<Cloud> {
    let habit = heap.habit();
    let mut field = Field {
        habit,
        thickness,
        wind,
        clouds: Vec::new(),
        cover: Cover::new(habit.layer, habit.piece),
    };
    for band in bands(&habit, density) {
        field.add(band, random);
    }
    for _ in 0..EXTRA_RUNS {
        if field.cover.share() >= (1.0 - SHORTFALL) * density {
            break;
        }
        for band in bands(&habit, density) {
            field.add(band, random);
            if field.cover.share() >= density {
                break;
            }
        }
    }
    field.clouds
}

const STEP: f64 = 100.0;

/// The sizes of a layer's clouds by Plank's law, largest first, each as often as it comes.
fn bands(habit: &Habit, density: f64) -> impl Iterator<Item = f64> + use<> {
    const SPREAD: f64 = 0.984;
    const FALL: f64 = 0.001;
    let Habit {
        layer,
        smallest,
        largest,
        ..
    } = *habit;
    (0..)
        .map(move |band| largest - STEP / 2.0 - STEP * f64::from(band))
        .take_while(move |size| *size > smallest)
        .flat_map(move |size| {
            let number = 2.0 * layer * layer * STEP * FALL.powi(3) * density / (PI * SPREAD)
                * (-FALL * size).exp();
            std::iter::repeat_n(size, number.max(0.0) as usize)
        })
}

impl Field {
    /// Adds a cloud about `size` metres wide.
    fn add(&mut self, size: f64, random: &mut Random) {
        let habit = self.habit;
        let width = size - STEP / 2.0 + random.fraction() * STEP;
        let depth = size - STEP / 2.0 + random.fraction() * STEP;
        let mean = (width + depth) / 2.0;
        let height = (mean / habit.largest).powf(-0.10) * habit.tallness * mean;
        if width.min(depth).min(height) <= habit.piece {
            return;
        }
        random.fraction();
        let piece = habit.piece.min(width / 4.0).min(depth / 4.0);
        let mut block = Block::new(&habit, [width, height, depth], piece, random);
        let spread = if let Some(updraught) = habit.updraught {
            block.lean(self.wind, updraught);
            block.spread()
        } else {
            block.room()
        };
        let size = spread + DVec3::splat(piece * MARGIN);
        let place = self.place(size, random);
        let pieces = block.grow(&habit, random);
        self.cover.mark(place, size);
        self.clouds.push(Cloud {
            place,
            size,
            piece,
            pieces,
        });
    }

    /// A place for a cloud of this size, clear of the others if one is found soon.
    fn place(&self, size: DVec3, random: &mut Random) -> DVec3 {
        let reach = |size: DVec3| size.x.max(size.z) / 2.0 * self.habit.distance;
        let room = DVec3::new(
            self.habit.layer - size.x,
            self.thickness,
            self.habit.layer - size.z,
        );
        let mut place = DVec3::ZERO;
        for _ in 0..TRIES {
            let [x, y, z] = std::array::from_fn(|_| random.fraction());
            // The library's own z goes south.
            place = DVec3::new((x - 0.5) * room.x, y * room.y, (0.5 - z) * room.z);
            let clear = self.clouds.iter().all(|other| {
                place.distance_squared(other.place) >= (reach(size) + reach(other.size)).powi(2)
            });
            if clear {
                break;
            }
        }
        place
    }
}

/// Which squares of a layer have a cloud over them.
struct Cover {
    side: usize,
    square: f64,
    covered: Vec<bool>,
    count: usize,
}

impl Cover {
    fn new(layer: f64, square: f64) -> Self {
        let side = (layer / square) as usize;
        Self {
            side,
            square,
            covered: vec![false; side * side],
            count: 0,
        }
    }

    fn share(&self) -> f64 {
        self.count as f64 / self.covered.len() as f64
    }

    fn mark(&mut self, place: DVec3, size: DVec3) {
        let side = self.side as i64;
        let half = side as f64 * self.square / 2.0;
        let squares = |middle: f64, width: f64| {
            let middle = ((middle + half) / self.square) as i64;
            let reach = (width / self.square / 2.0) as i64;
            middle - reach..middle + reach
        };
        for x in squares(place.x, size.x) {
            for z in squares(-place.z, size.z) {
                // A square past the side counts as one of the next row, as in the library.
                if let Ok(at) = usize::try_from(x + side * z)
                    && let Some(covered) = self.covered.get_mut(at)
                    && !std::mem::replace(covered, true)
                {
                    self.count += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
