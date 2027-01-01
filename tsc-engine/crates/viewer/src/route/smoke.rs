//! The smoke of trains and chimneys: letting it blow about, and gathering it for drawing
//! (spec: `particles.md`).

use particles::{Air, Dice, Quality, Seat, Sprite};
use render::{Puff, PuffGroup, PuffLight};
use world::{EmitterSpec, ParticleLight};

use super::*;

/// What all emitters share.
pub(super) struct Smoke {
    quality: Quality,
    dice: Dice,
    drawn: render::Smoke,
    sprites: Vec<Sprite>,
}

impl Default for Smoke {
    fn default() -> Self {
        Self {
            quality: Quality::default(),
            dice: Dice::new(1),
            drawn: render::Smoke::default(),
            sprites: Vec::new(),
        }
    }
}

impl Smoke {
    /// The smoke last gathered.
    pub fn drawn(&self) -> &render::Smoke {
        &self.drawn
    }
}

impl RouteView {
    /// How much smoke there is and how far away. Emitters that are there keep the room they have.
    pub fn set_smoke(&mut self, quality: Quality) {
        self.smoke.quality = quality;
    }

    /// Makes the train the place to look from, for what it does before the camera is anywhere.
    pub fn look_from_train(&mut self) {
        let place = self.train.as_ref().and_then(Train::driver_placement);
        self.seen_from = place.map(|place| place.position).or(self.seen_from);
    }

    /// Lets the chimneys smoke for `seconds` more, for a picture of scenery that has just been
    /// loaded.
    pub fn light_chimneys(&mut self, seconds: f64) {
        self.blow(seconds, false);
    }

    /// Lets `seconds` pass for the smoke.
    pub(super) fn blow_smoke(&mut self, seconds: f64) {
        self.blow(seconds, true);
    }

    /// That of the trains is left alone without `trains`.
    fn blow(&mut self, seconds: f64, trains: bool) {
        /// Seconds at most at a time, for when much has to pass at once.
        const STEP: f64 = 0.1;
        let Some(eye) = self.seen_from else { return };
        let Smoke { quality, dice, .. } = &mut self.smoke;
        let conditions = self.surroundings.conditions();
        let signals = self.train.as_ref().and_then(|train| train.signals.as_ref());
        let chimneys = self.chimney_tiles.values_mut().flatten();
        let mut chimneys: Vec<_> = chimneys
            .filter(|of| !signals.is_some_and(|all| all.is_off(of.object, &of.slots)))
            .collect();
        let mut drive = self.train.as_mut().and_then(|train| train.drive.as_mut());
        drive = drive.filter(|_| trains);
        let steps = (seconds / STEP).ceil().max(1.0) as u32;
        let part = seconds / f64::from(steps);
        if let Some(drive) = &mut drive {
            drive.work_exhausts(seconds as f32, eye, *quality);
        }
        for step in 1..=steps {
            let air = Air {
                speed: conditions.wind_speed,
                direction: conditions.wind_direction,
                seconds: self.clock - seconds + part * f64::from(step),
            };
            let mut seats: Vec<Seat> = { chimneys.iter_mut() }
                .map(|of| Seat {
                    emitter: &mut of.emitter,
                    control: &mut of.control,
                    place: of.place,
                    axes: of.axes,
                    velocity: Vec3::ZERO,
                })
                .collect();
            if let Some(drive) = &mut drive {
                seats.extend(drive.pipes().map(|pipe| pipe.seat()));
            }
            particles::step(&mut seats, &air, part as f32, eye, *quality, dice);
        }
        if let Some(drive) = drive {
            drive.note_exhausts();
        }
    }

    /// Finds out what there is to draw of it in a picture of `size`.
    pub(super) fn gather_smoke(&mut self, camera: &Camera, size: (u32, u32)) {
        let eye = camera.position;
        let sees = camera.sees(size.0 as f32 / size.1.max(1) as f32);
        let Smoke {
            quality,
            dice,
            drawn,
            sprites,
        } = &mut self.smoke;
        sprites.clear();
        let train = self.train.as_mut();
        let (mut drive, signals) = match train {
            Some(train) => (train.drive.as_mut(), train.signals.as_ref()),
            None => (None, None),
        };
        let chimneys = self.chimney_tiles.values_mut().flatten();
        let chimneys = chimneys
            .filter(|of| !signals.is_some_and(|all| all.is_off(of.object, &of.slots)))
            .map(|of| (&mut of.emitter, of.place, of.stays));
        let pipes = drive.iter_mut().flat_map(|drive| drive.pipes());
        let pipes = pipes.map(|pipe| (&mut pipe.emitter, pipe.place, false));
        let mut groups = Vec::new();
        for (emitter, place, stays) in chimneys.chain(pipes) {
            let first = sprites.len();
            emitter.draw(place, stays, eye, &sees, *quality, dice, sprites);
            if sprites.len() > first {
                let look = Look::of(emitter.spec());
                let art = self.source.fittings.puffs(&emitter.spec().texture);
                groups.extend(art.map(|art| (emitter.away(), first..sprites.len(), art, look)));
            }
        }
        // The farthest first.
        groups.sort_by(|a, b| b.0.total_cmp(&a.0));
        drawn.puffs.clear();
        drawn.groups.clear();
        for (_, own, art, look) in groups {
            let first = drawn.puffs.len() as u32;
            drawn.puffs.extend(sprites[own].iter().map(puff));
            drawn.groups.push(PuffGroup {
                puffs: first..drawn.puffs.len() as u32,
                art,
                light: look.light,
                intense: look.intense,
            });
        }
    }
}

/// How an emitter's particles are drawn.
struct Look {
    light: PuffLight,
    intense: bool,
}

impl Look {
    fn of(spec: &EmitterSpec) -> Self {
        Self {
            light: match spec.light {
                ParticleLight::Even => PuffLight::Even,
                ParticleLight::Emissive => PuffLight::Glowing,
                ParticleLight::Ball => PuffLight::Ball,
            },
            intense: spec.intense,
        }
    }
}

fn puff(sprite: &Sprite) -> Puff {
    let Sprite {
        place,
        half,
        turn,
        colour,
        uv,
    } = *sprite;
    Puff {
        place,
        half,
        turn,
        colour,
        uv,
    }
}
