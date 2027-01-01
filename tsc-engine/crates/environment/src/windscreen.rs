//! Rain on the windows of the vehicle looked from: where drops land, and when the water moves on.
//!
//! The water itself is a grid on the GPU (`render::windscreen`); this is what goes into it. Spec:
//! `tsc-spec/specs/windscreen-rain.md`.

use world::{PRECIPITATION_HAIL, PRECIPITATION_RAIN, PRECIPITATION_SLEET, PRECIPITATION_SNOW};

use crate::Conditions;

/// Cells along a side of the grid on a pane.
pub const GRID: usize = 512;
/// The most panes that get wet.
pub const PANES: usize = 8;

/// Seconds that have to go by before the water moves on.
const STEP: f32 = 0.03;
/// The most drops that land on a pane in a step.
const MOST: i32 = 512;
/// How many land each second at most, as a share of [`MOST`].
const LANDING: f32 = 9.1;
/// A density up to this is none.
const DRY: f32 = 0.0001;
/// Of what evaporates for each second without rain, and how much makes it start again.
const DRYING: f32 = 0.001;
const DRIED: f32 = 0.0005;
/// A drop heavier than this also wets the four cells round it.
const SPLASHES: u32 = 175;
/// Red, green and blue of a cell where nothing lands.
const NOTHING: u32 = 0x00FF_FFFF;

/// How much of a density lands on the glass (rule 5).
pub fn on_glass(conditions: &Conditions) -> f32 {
    let share = match conditions.precipitation_type {
        PRECIPITATION_RAIN => 1.0,
        PRECIPITATION_SLEET => 0.4,
        PRECIPITATION_HAIL => 0.6,
        PRECIPITATION_SNOW => 0.1,
        _ => 0.0,
    };
    conditions.precipitation_density * share
}

/// What falls on the glass.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Shower {
    /// See [`on_glass`].
    pub density: f32,
    /// Something keeps it off the camera. Then none of it lands.
    pub sheltered: bool,
    /// Drops more in each step that has any, as a share of the most there can be.
    pub boost: f32,
}

/// What lands in a cell from now on: its column and row, and 255 less the water with a random number.
pub type Landing = ([u16; 2], [u8; 2]);

/// One step of the water on all panes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Step {
    /// The panes are dry before it.
    pub anew: bool,
    /// See [`on_glass`].
    pub density: f32,
    /// What each cell loses.
    pub evaporation: f32,
    /// What has changed before the first pane's turn.
    pub before: Vec<Landing>,
    /// What changes at each pane's turn. All panes look at the same cells, one after another.
    pub landing: Vec<Vec<Landing>>,
}

/// Where a drop landed, and whether it splashed.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Landed {
    at: [usize; 2],
    splashed: bool,
}

/// The C library's `rand` of the original.
#[derive(Debug)]
struct Dice(u32);

impl Dice {
    /// 0 to 32767.
    fn roll(&mut self) -> i32 {
        self.0 = self.0.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.0 >> 16 & 0x7FFF) as i32
    }
}

#[derive(Debug, Default)]
struct Pane {
    /// What landed in the last step.
    landed: Vec<Landed>,
    /// Seconds since something last did.
    waited: f32,
}

/// The rain on the panes.
#[derive(Debug)]
pub struct Rain {
    dice: Dice,
    panes: Vec<Pane>,
    /// What lands in each cell, as blue, green, red and random bytes from the lowest. All panes
    /// share it, so each also gets the drops that the others have not taken away yet.
    cells: Vec<u32>,
    /// What changed when the camera went to another vehicle.
    before: Vec<Landing>,
    elapsed: f32,
    evaporation: f32,
    anew: bool,
    /// Water may have got on a pane since they were last dry.
    wet: bool,
}

impl Default for Rain {
    fn default() -> Self {
        let mut cells = vec![NOTHING; GRID * GRID];
        let mut number = 0_u32;
        for column in 0..GRID {
            for row in 0..GRID {
                number = number.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                cells[row * GRID + column] |= ((number >> 4) % 255) << 24;
            }
        }
        Self {
            dice: Dice(1),
            panes: Vec::new(),
            cells,
            before: Vec::new(),
            elapsed: 0.0,
            evaporation: 0.0,
            anew: false,
            wet: false,
        }
    }
}

impl Rain {
    /// Goes to a vehicle with this many panes, which are dry.
    pub fn enter(&mut self, panes: usize) {
        for pane in 0..self.panes.len() {
            let taken = self.take_away(pane);
            let taken = taken.into_iter().map(|at| self.landing(at));
            let taken: Vec<_> = taken.collect();
            self.before.extend(taken);
        }
        self.panes.resize_with(panes.min(PANES), Pane::default);
        self.anew = true;
        self.wet = false;
    }

    /// For each cell, row by row, a number with a random one in its highest byte. It is what there is
    /// before anything lands.
    pub fn cells(&self) -> &[u32] {
        &self.cells
    }

    /// How many panes there are.
    pub fn panes(&self) -> usize {
        self.panes.len()
    }

    /// Lets `seconds` pass. There is at most one step in them, as long as they may be. `None`
    /// without one, or if it would change nothing.
    pub fn advance(&mut self, seconds: f32, shower: Shower) -> Option<Step> {
        if self.panes.is_empty() && !self.anew {
            return None;
        }
        self.elapsed += seconds;
        if self.elapsed < STEP && !self.anew {
            return None;
        }
        let elapsed = std::mem::take(&mut self.elapsed);
        let falling = if shower.sheltered {
            0.0
        } else {
            shower.density
        };
        // It adds up over some steps and then starts again.
        if self.evaporation >= DRIED {
            self.evaporation = 0.0;
        }
        self.evaporation += (1.0 - falling) * elapsed * DRYING;
        let counts: Vec<_> = (0..self.panes.len())
            .map(|pane| self.count(pane, elapsed, falling, shower.boost))
            .collect();
        let landing = (counts.into_iter().enumerate())
            .map(|(pane, count)| self.land(pane, count))
            .collect();
        // A blade gathers water wherever it rains, even if no drop lands.
        self.wet |= shower.density > 0.0 || self.panes.iter().any(|pane| !pane.landed.is_empty());
        let anew = std::mem::take(&mut self.anew);
        (self.wet || anew).then_some(Step {
            anew,
            density: shower.density,
            evaporation: self.evaporation,
            before: std::mem::take(&mut self.before),
            landing,
        })
    }

    /// How many drops land on a pane after `elapsed` seconds more.
    fn count(&mut self, pane: usize, elapsed: f32, falling: f32, boost: f32) -> usize {
        if falling <= DRY {
            return 0;
        }
        let waited = &mut self.panes[pane].waited;
        *waited += elapsed;
        let most = ((*waited * (falling * MOST as f32 * LANDING)) as i32).clamp(0, MOST);
        if most == 0 {
            return 0;
        }
        let more = (boost * MOST as f32) as i32;
        let count = (self.dice.roll() % most + more).clamp(0, MOST);
        if count > 0 {
            *waited = 0.0;
        }
        count as usize
    }

    /// Takes away what landed on a pane in the last step. Gives the cells it was in.
    fn take_away(&mut self, pane: usize) -> Vec<[usize; 2]> {
        let mut changed = Vec::new();
        for Landed { at, splashed } in std::mem::take(&mut self.panes[pane].landed) {
            changed.push(at);
            if splashed {
                changed.extend(round(at));
            }
        }
        for &at in &changed {
            self.cells[index(at)] |= NOTHING;
        }
        changed
    }

    /// Takes away what landed on a pane in the last step and lets `count` drops land. Gives the
    /// cells that changes.
    fn land(&mut self, pane: usize, count: usize) -> Vec<Landing> {
        let mut changed = self.take_away(pane);
        let places: Vec<_> = (0..count)
            .map(|_| [(); 2].map(|()| (self.dice.roll() % MOST) as usize))
            .collect();
        let landed = places.into_iter().map(|at| {
            let mass = (self.dice.roll() % 188 + 12) as u32;
            let splashed = mass > SPLASHES;
            let mut wet = |at, mass: u32| {
                let cell = &mut self.cells[index(at)];
                *cell = cell.wrapping_sub(mass << 16 | 0x8080);
                changed.push(at);
            };
            if splashed {
                wet(at, mass / 2);
                round(at).for_each(|near| wet(near, mass / 4));
            } else {
                wet(at, mass);
            }
            Landed { at, splashed }
        });
        self.panes[pane].landed = landed.collect();
        changed.into_iter().map(|at| self.landing(at)).collect()
    }

    /// What lands in a cell now.
    fn landing(&self, at: [usize; 2]) -> Landing {
        let [_, _, red, random] = self.cells[index(at)].to_le_bytes();
        (at.map(|place| place as u16), [red, random])
    }
}

fn index([column, row]: [usize; 2]) -> usize {
    row * GRID + column
}

/// The cells beside, above and below one.
fn round([column, row]: [usize; 2]) -> impl Iterator<Item = [usize; 2]> {
    let places = [
        (Some(column), row.checked_sub(1)),
        (column.checked_sub(1), Some(row)),
        (Some(column), Some(row + 1)),
        (Some(column + 1), Some(row)),
    ];
    let places = places.into_iter();
    let places = places.filter_map(|(column, row)| Some([column?, row?]));
    places.filter(|at| at.iter().all(|&place| place < GRID))
}

#[cfg(test)]
mod tests;
