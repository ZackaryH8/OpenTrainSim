//! The game's own rain and snow, of a legacy (`RW_…`) weather.

use environment::{Conditions, Look};
use glam::{DVec3, Vec3};
use render::{Drop, DropKind, DropLight, Precipitation};

use super::{Dice, Shelter, Step};

/// How many there are at density 1.
const MOST: usize = 6000;

/// Metres along a side of the box they are in.
const SIDE: f32 = 40.0;

/// Metres from the camera to the middle of the box, the way it looks.
const AHEAD: f32 = SIDE * 0.5 * 1.1;

/// Metres from the camera within which none is shown.
const NEAR: f32 = 6.0;

/// The most metres a drop is drawn out.
const LONGEST: f32 = 4.0;

#[derive(Debug, Default)]
pub(super) struct Drops {
    /// Their places from the camera, and the metres a second each goes its own way.
    drops: Vec<(Vec3, Vec3)>,
}

impl Drops {
    pub fn frame(
        &mut self,
        conditions: &Conditions,
        look: &Look,
        step: &Step,
        shelters: &[Shelter],
    ) -> Precipitation {
        if self.drops.is_empty() {
            let mut dice = Dice(0x2A);
            self.drops.extend((0..MOST).map(|_| {
                let own = Vec3::splat(0.03) - dice.place() * 0.06;
                let own = Vec3::new(own.x, -dice.roll() * 0.02, own.z);
                (dice.place() * SIDE, own)
            }));
        }
        let (sine, cosine) = conditions.wind_direction.sin_cos();
        let velocity = Vec3::new(
            sine * conditions.wind_speed,
            -conditions.precipitation_speed,
            cosine * conditions.wind_speed,
        );
        let seconds = step.seconds.min(1.0 / 15.0);
        let corner = step.forward * AHEAD - SIDE / 2.0;
        let near: Vec<_> = shelters
            .iter()
            .filter(|shelter| shelter.is_near(step.eye, SIDE))
            .collect();
        let count = (conditions.precipitation_density.clamp(0.0, 1.0) * MOST as f32) as usize;
        let mut shown = Vec::with_capacity(count);
        for (place, own) in &mut self.drops[..count] {
            let moved = *place + (velocity + *own) * seconds - step.moved;
            let within = (moved - corner) / SIDE;
            *place = corner + (within - within.floor()) * SIDE;
            let world = step.eye + DVec3::from(*place);
            let hidden = place.length_squared() < NEAR * NEAR
                || near.iter().any(|shelter| shelter.contains(world));
            if !hidden {
                shown.push(Drop {
                    place: place.to_array(),
                    kind: 0,
                });
            }
        }
        // Drawn out along how it goes by the camera in a frame of 1/60 s, so at speed rain slants.
        let streak = (velocity / 60.0 - step.moved) * look.streak;
        let [top, bottom] = look.alpha;
        Precipitation {
            kinds: vec![DropKind {
                ends: [Vec3::ZERO, -streak.clamp_length_max(LONGEST)],
                flat: look.offset,
                uv: look.uv,
                alpha: [bottom, top],
                colour: [1.0; 3],
                light: DropLight::Game,
                ..DropKind::default()
            }],
            drops: shown,
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::Mat3;

    use super::*;

    fn weather(density: f32) -> Conditions {
        Conditions {
            precipitation_density: density,
            precipitation_speed: 30.0,
            wind_speed: 6.0,
            ..Conditions::default()
        }
    }

    fn step(seconds: f32, moved: Vec3) -> Step {
        Step {
            seconds,
            eye: DVec3::new(1000.0, 50.0, -3000.0),
            moved,
            forward: Vec3::Z,
        }
    }

    fn look() -> Look {
        Look {
            streak: 4.0,
            ..Look::default()
        }
    }

    #[test]
    fn they_fill_a_box_ahead_of_the_camera() {
        let mut drops = Drops::default();
        let found = drops.frame(&weather(0.5), &look(), &step(0.02, Vec3::ZERO), &[]);
        assert!((2700..=3000).contains(&found.drops.len()));
        for drop in &found.drops {
            let [x, y, z] = drop.place;
            assert!(x.abs() <= 20.01 && y.abs() <= 20.01 && (1.99..=42.01).contains(&z));
            assert!(Vec3::from(drop.place).length() >= NEAR);
        }
    }

    #[test]
    fn a_drop_blows_with_the_wind_and_stays_put_in_the_world() {
        let mut drops = Drops::default();
        drops.frame(&weather(1.0), &look(), &step(0.0, Vec3::ZERO), &[]);
        drops.drops[0] = (Vec3::new(0.0, 0.0, 20.0), Vec3::ZERO);
        let ahead = Vec3::new(0.0, 0.0, 1.0);
        drops.frame(&weather(1.0), &look(), &step(0.05, ahead), &[]);
        let expected = Vec3::new(0.0, -1.5, 19.3);
        assert!(drops.drops[0].0.abs_diff_eq(expected, 1e-4));
    }

    #[test]
    fn speed_draws_them_out() {
        let mut drops = Drops::default();
        let mut top = |moved| {
            let found = drops.frame(&weather(1.0), &look(), &step(0.02, moved), &[]);
            found.kinds[0].ends[1]
        };
        assert!(top(Vec3::ZERO).abs_diff_eq(Vec3::new(0.0, 2.0, -0.4), 1e-4));
        assert!(top(Vec3::Z * 0.5).abs_diff_eq(Vec3::new(0.0, 2.0, 1.6), 1e-4));
        assert!((top(Vec3::Z * 5.0).length() - LONGEST).abs() < 1e-4);
    }

    #[test]
    fn a_shelter_keeps_them_out() {
        let mut drops = Drops::default();
        let here = step(0.02, Vec3::ZERO);
        let all = Shelter {
            centre: here.eye,
            axes: Mat3::IDENTITY,
            half: Vec3::splat(100.0),
        };
        let found = drops.frame(&weather(1.0), &look(), &here, &[all]);
        assert!(found.drops.is_empty());
    }
}
