//! How a cloud grows in a block of cells, from vapour to cloud.

use std::f64::consts::TAU;

use glam::{DVec2, DVec3};

use super::{Habit, Piece, VARIATION};
use crate::Random;

/// What there is in a cell.
#[derive(Debug, Clone, Copy, Default)]
struct Cell {
    /// Its place from the middle of the block's bottom, with z to the south.
    place: DVec3,
    vapour: bool,
    active: bool,
    cloud: bool,
    /// The turn and the scale of its board, once it has one.
    board: Option<(f64, f64)>,
}

/// The cells that a cloud can fill.
pub(super) struct Block {
    /// The cells along x, up and along z.
    counts: [usize; 3],
    piece: f64,
    /// How near the middle each cell is, 0 at the edge of the cloud.
    nearness: Vec<f64>,
    cells: Vec<Cell>,
    /// Whether the cloud grows from its base rather than from its middle.
    from_base: bool,
}

impl Block {
    /// A block for a cloud of this width, height and depth, with its first vapour.
    pub fn new(habit: &Habit, size: [f64; 3], piece: f64, random: &mut Random) -> Self {
        let counts = size.map(|side| (side / piece) as usize);
        let from_base = habit.piece > 100.0;
        let mut block = Self {
            counts,
            piece,
            nearness: Vec::new(),
            cells: Vec::new(),
            from_base,
        };
        let [wide, high, deep] = counts;
        let corner = DVec3::new(wide as f64, 0.0, deep as f64) * piece / -2.0;
        let most = (piece / 2.0 - 1.0).max(0.0) as u32;
        let moves = piece > 2.0;
        for x in 0..wide {
            for z in 0..deep {
                for y in 0..high {
                    let nearness = block.nearness_at(x, y, z);
                    let mut place = corner + DVec3::new(x as f64, y as f64, z as f64) * piece;
                    if moves {
                        place.x += f64::from(random.up_to(most));
                        if from_base {
                            place.y += f64::from(random.up_to(most));
                        }
                        place.z += f64::from(random.up_to(most));
                    }
                    block.nearness.push(nearness);
                    block.cells.push(Cell {
                        place,
                        vapour: random.fraction() * nearness > 1.0 - habit.first_vapour,
                        ..Cell::default()
                    });
                }
            }
        }
        block.seed();
        block
    }

    fn nearness_at(&self, x: usize, y: usize, z: usize) -> f64 {
        let [wide, high, deep] = self.counts.map(|count| count as f64);
        let across = |at: usize, count: f64| (at as f64 / (count / 2.0) - 1.0).powi(2);
        let up = if self.from_base {
            (y as f64 / high).powi(2)
        } else {
            across(y, high)
        };
        let nearness = (1.0 - (up + across(x, wide) + across(z, deep))).max(0.0);
        if self.from_base && y == 0 {
            nearness * 2.0
        } else {
            nearness
        }
    }

    fn at(&self, x: usize, y: usize, z: usize) -> usize {
        (x * self.counts[2] + z) * self.counts[1] + y
    }

    /// Makes the cells active that the cloud grows from.
    fn seed(&mut self) {
        let [wide, high, deep] = self.counts;
        if self.from_base {
            if wide >= 4 && deep >= 4 {
                for x in [wide / 4, wide - wide / 4] {
                    for z in [deep / 4, deep - deep / 4] {
                        let at = self.at(x, 0, z);
                        self.cells[at].active = true;
                    }
                }
            }
        } else if wide >= 2 && deep >= 2 {
            let at = self.at(wide / 2, high / 2, deep / 2);
            self.cells[at].active = true;
        }
    }

    /// Leans the block with the wind, about its middle.
    pub fn lean(&mut self, wind: DVec2, updraught: f64) {
        let [wide, high, _] = self.counts;
        let rise = (high - 1) as f64 * self.piece;
        let updraught = updraught.max(wind.length() * rise / (wide as f64 * self.piece));
        for (at, cell) in self.cells.iter_mut().enumerate() {
            let above = (at % high) as f64 * self.piece - rise / 2.0;
            let moved = wind * (above / updraught);
            cell.place += DVec3::new(moved.x, 0.0, -moved.y);
        }
    }

    /// How far apart the outermost cells are.
    pub fn spread(&self) -> DVec3 {
        let places = || self.cells.iter().map(|cell| cell.place);
        let most = places().reduce(DVec3::max).unwrap_or_default();
        let least = places().reduce(DVec3::min).unwrap_or_default();
        most - least
    }

    /// The size of the block with a cell more on every side.
    pub fn room(&self) -> DVec3 {
        let [wide, high, deep] = self.counts.map(|count| count as f64);
        DVec3::new(wide + 2.0, high, deep + 2.0) * self.piece
    }

    /// Whether a cell one or two away is active.
    fn is_by_an_active_one(&self, [x, y, z]: [usize; 3]) -> bool {
        let [wide, high, deep] = self.counts;
        let active = |x, y, z| self.cells[self.at(x, y, z)].active;
        [1, 2].into_iter().any(|away| {
            (x + away < wide && active(x + away, y, z))
                || (x >= away && active(x - away, y, z))
                || (z + away < deep && active(x, y, z + away))
                || (z >= away && active(x, y, z - away))
                || (y >= away && active(x, y - away, z))
        }) || (!self.from_base && y + 1 < high && active(x, y + 1, z))
    }

    /// Lets the cloud grow, and gives its pieces.
    pub fn grow(mut self, habit: &Habit, random: &mut Random) -> Vec<Piece> {
        for _ in 0..habit.steps {
            self.step(habit, random);
        }
        self.cells
            .iter()
            .filter(|cell| cell.cloud)
            .filter_map(|cell| {
                let (turn, scale) = cell.board?;
                Some(Piece {
                    place: DVec3::new(cell.place.x, cell.place.y, -cell.place.z),
                    turn,
                    scale,
                })
            })
            .collect()
    }

    fn step(&mut self, habit: &Habit, random: &mut Random) {
        let [wide, high, deep] = self.counts;
        for x in 0..wide {
            for z in 0..deep {
                for y in 0..high {
                    let by_active = self.is_by_an_active_one([x, y, z]);
                    let at = self.at(x, y, z);
                    let nearness = self.nearness[at];
                    let cell = &mut self.cells[at];
                    let was_active = cell.active;
                    let spreads = !was_active && cell.vapour && by_active;
                    cell.active = random.fraction() < nearness * habit.transition || spreads;
                    let stays = cell.vapour && !was_active;
                    cell.vapour = random.fraction() < nearness * habit.vapour || stays;
                    let lasts = random.fraction() > (1.0 - nearness) * habit.extinction;
                    cell.cloud = (cell.cloud || was_active) && lasts;
                    if cell.cloud {
                        random.fraction();
                        cell.board.get_or_insert_with(|| {
                            let turn = random.fraction() * TAU;
                            (turn, 1.0 + (random.fraction() * 2.0 - 1.0) * VARIATION)
                        });
                    }
                }
            }
        }
    }
}
