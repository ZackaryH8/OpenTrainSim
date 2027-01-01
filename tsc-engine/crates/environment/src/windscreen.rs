//! Raindrops on a pane of glass: they land, stay, join, run down and are wiped away.
//!
//! Spec: `tsc-spec/specs/windscreen-rain.md`; rule numbers below are from there. The original
//! moves water between the cells of a grid. Here each drop is a thing of its own (D07,
//! Q161).

use glam::{Vec2, Vec3};

mod pictures;
#[cfg(test)]
mod tests;

pub use pictures::{Glass, Mask, Picture};

/// Seconds of one step.
const STEP: f32 = 1.0 / 30.0;
/// The most seconds worked out at once. What was on the glass before has run off by then.
const LONGEST: f32 = 30.0;

// ASSUMPTION(Q161): how many drops land, how large they are and how fast they run and dry is set by
// the original's program, not its data. These were chosen by eye.
/// Drops that land in a second on a whole texture's worth of glass in the densest rain.
const LANDING: f32 = 6000.0;
/// Half the width of a drop of mass 1, in texture coordinates.
const RADIUS: f32 = 0.0035;
/// The masses drops land with. Small ones are the most common.
const LANDS_WITH: [f32; 2] = [0.03, 0.8];
/// A drop grows no heavier: the rest runs ahead of it.
const HEAVIEST: f32 = 1.6;
/// Lighter ones have dried up.
const LIGHTEST: f32 = 0.01;
/// The most drops on one pane.
const MOST: usize = 8000;
/// The mass that a drop on upright glass needs to start to run. To keep running takes a quarter
/// (rule 6).
const STARTS: f32 = 1.0;
const KEEPS: f32 = STARTS / 4.0;
/// Texture heights a second for each unit of pull beyond what holds the drop.
const SPEED: f32 = 0.25;
const FASTEST: f32 = 0.7;
/// How quickly a drop gets to its speed, a second.
const EAGERNESS: f32 = 6.0;
/// How far a running drop strays to the sides, for its speed.
const STRAY: f32 = 0.9;
/// The share of its mass a running drop leaves behind for each of its own widths (rule 5).
const LEAVES: f32 = 0.05;
/// Texture heights between the beads of a trail.
const BEADS: f32 = 0.006;
/// Mass lost in a second once nothing lands.
const DRYING: f32 = 0.012;
/// The share of the airflow that gets hold of the water (rule 4), and the speed at which the air
/// would push as hard as gravity pulls, metres a second.
const AIR_SHARE: f32 = 0.4;
const AIR_SPEED: f32 = 12.0;

/// One drop on the glass, in texture coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bead {
    /// Where it is on the glass.
    pub at: Vec2,
    /// A second.
    pub velocity: Vec2,
    mass: f32,
    /// How far it has run since it last left something.
    run: f32,
}

impl Bead {
    fn resting(at: Vec2, mass: f32) -> Self {
        Self {
            at,
            velocity: Vec2::ZERO,
            mass,
            run: 0.0,
        }
    }

    /// Half its width.
    pub fn radius(&self) -> f32 {
        RADIUS * self.mass.cbrt()
    }
}

/// What the weather and the train do to the glass.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Shower {
    /// 0 to 1.
    pub density: f32,
    /// How the vehicle moves through the air, in its own axes: right, up and forward, metres a
    /// second.
    pub motion: Vec3,
}

/// The water on the glass of one wiper pair.
#[derive(Debug, Clone)]
pub struct Pane {
    glass: Glass,
    /// Of each of its blades.
    masks: [Option<Mask>; 2],
    /// Where the blades were, 0 to 1.
    blades: [Option<f32>; 2],
    beads: Vec<Bead>,
    /// Which beads lie in each cell of the texture.
    cells: Cells,
    /// Parts of a drop still to land, and of a step still to be made.
    due: f32,
    behind: f32,
    dice: Dice,
}

impl Pane {
    /// A dry pane of `glass`, wiped by the blades that `masks` are of.
    pub fn new(glass: Glass, masks: [Option<Mask>; 2]) -> Self {
        Self {
            glass,
            masks,
            blades: [None; 2],
            beads: Vec::new(),
            cells: Cells::new(),
            due: 0.0,
            behind: 0.0,
            dice: Dice(0x9E37_79B9),
        }
    }

    /// The drops on the glass now, for whoever draws them.
    pub fn beads(&self) -> &[Bead] {
        &self.beads
    }

    /// Lets `seconds` pass, in which the blades got to `blades`: 0 to 1, or `None` for one that is
    /// not there.
    pub fn advance(&mut self, seconds: f32, shower: Shower, blades: [Option<f32>; 2]) {
        self.wipe(blades);
        self.behind += seconds.clamp(0.0, LONGEST);
        while self.behind >= STEP {
            self.behind -= STEP;
            self.step(shower);
        }
    }

    /// Takes away what the blades went over (rule 7).
    fn wipe(&mut self, blades: [Option<f32>; 2]) {
        let before = std::mem::replace(&mut self.blades, blades);
        for ((mask, before), now) in self.masks.iter().zip(before).zip(blades) {
            let (Some(mask), Some(before), Some(now)) = (mask, before, now) else {
                continue;
            };
            if before == now {
                continue;
            }
            let (low, high) = (before.min(now), before.max(now));
            // ASSUMPTION(Q162): a jump over more than half of the way is the animation starting
            // again, which goes over both ends and not the middle.
            let again = high - low > 0.5;
            self.beads.retain(|bead| {
                let Some(at) = mask.passed_at(bead.at) else {
                    return true;
                };
                (low..=high).contains(&at) == again
            });
        }
    }

    fn step(&mut self, shower: Shower) {
        self.cells.fill(&self.beads);
        self.land(shower.density.clamp(0.0, 1.0));
        self.run(shower.motion);
        if shower.density <= 0.0 {
            for bead in &mut self.beads {
                bead.mass -= DRYING * STEP;
            }
        }
        self.beads.retain(|bead| bead.mass > LIGHTEST);
    }

    fn land(&mut self, density: f32) {
        self.due += LANDING * density * STEP;
        while self.due >= 1.0 {
            self.due -= 1.0;
            let at = Vec2::new(self.dice.roll(), self.dice.roll());
            let small = self.dice.roll().powi(3);
            let mass = LANDS_WITH[0] + (LANDS_WITH[1] - LANDS_WITH[0]) * small;
            if !self.glass.is_clear(at) {
                continue;
            }
            let new = Bead::resting(at, mass);
            let touched = self.cells.near(at).find(|&other| {
                let bead = &self.beads[other];
                bead.at.distance(at) < bead.radius().max(new.radius())
            });
            if let Some(other) = touched {
                let bead = &mut self.beads[other];
                bead.mass = (bead.mass + mass).min(HEAVIEST);
            } else if self.beads.len() < MOST {
                self.cells.add(self.beads.len(), at);
                self.beads.push(new);
            }
        }
    }

    fn run(&mut self, motion: Vec3) {
        // The air presses with the square of its speed.
        let air = -motion * motion.length() / (AIR_SPEED * AIR_SPEED) * AIR_SHARE;
        let force = Vec3::NEG_Y + air;
        let mut left = Vec::new();
        for index in 0..self.beads.len() {
            let mut bead = self.beads[index];
            if bead.mass <= 0.0 {
                continue;
            }
            let pull = self.glass.along(bead.at, force) * bead.mass;
            let strength = pull.length();
            let running = bead.velocity != Vec2::ZERO;
            if strength < if running { KEEPS } else { STARTS } {
                self.beads[index].velocity = Vec2::ZERO;
                continue;
            }
            let way = pull / strength;
            let speed = ((strength - KEEPS) * SPEED).min(FASTEST);
            let stray = way.perp() * (self.dice.roll() * 2.0 - 1.0) * STRAY;
            let wanted = way * speed + stray * speed;
            bead.velocity += (wanted - bead.velocity) * (EAGERNESS * STEP);
            let moved = bead.velocity * STEP;
            bead.at += moved;
            if !self.glass.is_clear(bead.at) {
                // Over the edge of the glass.
                bead.mass = 0.0;
                self.beads[index] = bead;
                continue;
            }
            // It takes with it what it touches.
            for other in self.cells.near(bead.at) {
                let touched = &mut self.beads[other];
                if other != index
                    && touched.mass > 0.0
                    && touched.mass <= bead.mass
                    && touched.at.distance(bead.at) < touched.radius() + bead.radius()
                {
                    bead.mass = (bead.mass + touched.mass).min(HEAVIEST);
                    touched.mass = 0.0;
                }
            }
            bead.run += moved.length();
            if bead.run >= BEADS {
                let widths = bead.run / (2.0 * bead.radius());
                let mass = bead.mass * (LEAVES * widths).min(0.5);
                bead.mass -= mass;
                bead.run = 0.0;
                // Far enough behind not to be taken up again.
                let behind = bead.velocity.normalize_or_zero() * bead.radius() * 2.5;
                let aside = way.perp() * (self.dice.roll() - 0.5) * bead.radius();
                left.push(Bead::resting(bead.at - behind + aside, mass));
            }
            self.beads[index] = bead;
        }
        let room = MOST.saturating_sub(self.beads.len());
        self.beads.extend(left.into_iter().take(room));
    }
}

/// Which beads are where, so that only near ones are compared.
#[derive(Debug, Clone)]
struct Cells(Vec<Vec<u32>>);

impl Cells {
    /// Along a side. A cell is wider than two of the heaviest drops reach.
    const ACROSS: i32 = 64;

    fn new() -> Self {
        Self(vec![Vec::new(); (Self::ACROSS * Self::ACROSS) as usize])
    }

    fn cell(at: Vec2) -> [i32; 2] {
        let cell = |along: f32| ((along * Self::ACROSS as f32) as i32).clamp(0, Self::ACROSS - 1);
        [cell(at.x), cell(at.y)]
    }

    fn fill(&mut self, beads: &[Bead]) {
        self.0.iter_mut().for_each(Vec::clear);
        for (index, bead) in beads.iter().enumerate() {
            self.add(index, bead.at);
        }
    }

    fn add(&mut self, index: usize, at: Vec2) {
        let [x, y] = Self::cell(at);
        self.0[(y * Self::ACROSS + x) as usize].push(index as u32);
    }

    /// The beads that were in the cell of `at` and those round it.
    fn near(&self, at: Vec2) -> impl Iterator<Item = usize> {
        let [x, y] = Self::cell(at);
        let round = |middle: i32| (middle - 1).max(0)..=(middle + 1).min(Self::ACROSS - 1);
        round(y)
            .flat_map(move |y| round(x).map(move |x| (y * Self::ACROSS + x) as usize))
            .flat_map(|cell| self.0[cell].iter().map(|&index| index as usize))
    }
}

/// Numbers that look random (xorshift).
#[derive(Debug, Clone)]
struct Dice(u32);

impl Dice {
    /// From 0 up to 1.
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }
}
