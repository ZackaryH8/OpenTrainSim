//! What is drawn of an emitter's particles: squares that face the camera.

use glam::{DVec3, Vec3};
use world::EmitterSpec;

use crate::emitter::Particle;
use crate::{Dice, Emitter, Quality};

/// A particle to draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sprite {
    /// Relative to the camera.
    pub place: Vec3,
    /// Half its side, metres.
    pub half: f32,
    /// Radians it is turned to the left.
    pub turn: f32,
    pub colour: [u8; 4],
    /// Left, top, right and bottom of its part of the texture.
    pub uv: [f32; 4],
}

impl Emitter {
    /// Adds what is to be drawn of it with the camera at `eye`, in the order to draw it. `sees`
    /// tells whether some of a ball, by its middle relative to the camera and its radius, may be in
    /// view. `stays` if it stands on something that never moves: what does is never out of view.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        place: DVec3,
        stays: bool,
        eye: DVec3,
        sees: impl Fn(Vec3, f32) -> bool,
        quality: Quality,
        dice: &mut Dice,
        sprites: &mut Vec<Sprite>,
    ) {
        let from = (place - eye).as_vec3();
        self.away = from.length();
        let radius = self.spec.radius;
        // Coming into view also wakes one that had stopped.
        self.awake = !stays || radius <= 0.0 || sees(from, radius);
        let solid = quality.solid(self.away);
        if !self.awake || solid <= 0.0 || self.live == 0 {
            return;
        }
        let spec = self.spec.clone();
        let (grid, pictures) = (
            u32::from(spec.grid.max(1)),
            u32::from(spec.grid.max(1)).pow(2),
        );
        for slot in order(self.cursor, self.slots.len()) {
            let Some(particle) = &mut self.slots[slot] else {
                continue;
            };
            let age = (self.clock - particle.born) as f32;
            let share = age / particle.life;
            let [r, g, b, alpha] = colour(&spec, particle, share);
            let alpha = alpha * solid;
            if alpha <= 0.0 {
                continue;
            }
            if spec.picture_time > 0.0 && particle.shown >= spec.picture_time {
                particle.shown = 0.0;
                let next = if spec.random_pictures {
                    dice.roll().unsigned_abs()
                } else {
                    particle.picture + 1
                };
                particle.picture = next % pictures;
            }
            let (column, row) = (particle.picture % grid, particle.picture / grid);
            let edge = |at: u32| at as f32 / grid as f32;
            sprites.push(Sprite {
                place: (particle.place - eye).as_vec3(),
                half: particle.size + (spec.final_size - particle.size) * share,
                turn: particle.spin * age,
                colour: [r, g, b, alpha].map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8),
                uv: [edge(column), edge(row), edge(column + 1), edge(row + 1)],
            });
        }
    }
}

/// The slots in the order they are drawn: backwards from the one before that filled last, and
/// round. The last slot of all only comes up as the first of the order, and is left out otherwise.
fn order(cursor: usize, count: usize) -> impl Iterator<Item = usize> {
    let start = match cursor {
        0 | 1 => count.saturating_sub(1),
        _ => cursor - 1,
    };
    let rest = (start + 1..count.saturating_sub(1)).rev();
    (0..=start)
        .rev()
        .chain(rest)
        .filter(move |&slot| slot < count)
}

/// The colour `share` of the way through a particle's life.
fn colour(spec: &EmitterSpec, particle: &Particle, share: f32) -> [f32; 4] {
    let [first, second, last] = spec.colours;
    let middle = spec.middle;
    let (from, to, along) = if !spec.switches_colour {
        (first, first, 0.0)
    } else if share < middle {
        (first, second, share / middle)
    } else {
        (second, last, (middle - share) / (middle - 1.0))
    };
    std::array::from_fn(|i| (from[i] + (to[i] - from[i]) * along) * particle.tint[i])
}
