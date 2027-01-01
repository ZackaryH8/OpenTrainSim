use std::sync::Arc;

use glam::{DVec3, Mat3, Vec3};
use world::{EmitterSpec, ParticleLight};

use super::*;

/// One particle a second for ten seconds, still and all alike.
fn spec() -> EmitterSpec {
    EmitterSpec {
        most: 30,
        release: 1,
        roll_off: 0,
        restart_after: 0.0,
        restarts: false,
        velocity: [0.0; 3],
        gravity: [0.0; 3],
        spread: [0.0; 2],
        rate: 1.0,
        variance: 0.0,
        resistance: 0.0,
        intense: false,
        switches_colour: false,
        colours: [
            [1.0, 1.0, 1.0, 1.0],
            [0.5, 1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0, 0.0],
        ],
        middle: 0.5,
        spin: 0.0,
        size: 1.0,
        final_size: 3.0,
        life: 10.0,
        random_pictures: false,
        texture: String::new(),
        grid: 2,
        picture_time: 0.0,
        light: ParticleLight::Even,
        radius: 5.0,
    }
}

/// An emitter at the origin with the camera `away` metres off.
struct Bench {
    emitter: Emitter,
    control: Control,
    away: f64,
    quality: Quality,
    dice: Dice,
    axes: Mat3,
    velocity: Vec3,
}

impl Bench {
    fn new(spec: EmitterSpec) -> Self {
        Self {
            control: Control::of(&spec),
            emitter: Emitter::new(Arc::new(spec)),
            away: 0.0,
            quality: Quality::High,
            dice: Dice::new(1),
            axes: Mat3::IDENTITY,
            velocity: Vec3::ZERO,
        }
    }

    fn eye(&self) -> DVec3 {
        DVec3::new(0.0, 0.0, -self.away)
    }

    fn step(&mut self, seconds: f32) -> usize {
        let eye = self.eye();
        let mut seats = [Seat {
            emitter: &mut self.emitter,
            control: &mut self.control,
            place: DVec3::ZERO,
            axes: self.axes,
            velocity: self.velocity,
        }];
        let air = Air::default();
        step(&mut seats, &air, seconds, eye, self.quality, &mut self.dice);
        self.emitter.count()
    }

    fn draw(&mut self, sees: bool) -> Vec<Sprite> {
        let (eye, mut sprites) = (self.eye(), Vec::new());
        self.emitter.draw(
            DVec3::ZERO,
            true,
            eye,
            |_, _| sees,
            self.quality,
            &mut self.dice,
            &mut sprites,
        );
        sprites
    }
}

#[test]
fn quality_divides_what_there_is_room_for_and_what_a_restart_brings() {
    let mut bench = Bench::new(EmitterSpec {
        release: 30,
        ..spec()
    });
    bench.quality = Quality::Low;
    // The first release is whole, with room for a third.
    assert_eq!(bench.step(1.5), 10);
    assert_eq!(bench.emitter.slots.len(), 10);
    let mut bench = Bench::new(EmitterSpec {
        release: 6,
        ..spec()
    });
    bench.quality = Quality::Low;
    bench.emitter.restart(Quality::Low);
    assert_eq!(bench.step(1.5), 3);
}

#[test]
fn a_release_keeps_what_is_less_than_a_particle_for_the_next() {
    let mut bench = Bench::new(spec());
    assert_eq!(bench.step(1.0), 0);
    assert_eq!(bench.step(0.5), 1);
    assert_eq!(bench.step(0.25), 1);
    assert_eq!(bench.step(0.5), 2);
}

#[test]
fn farther_away_less_is_released_and_then_none() {
    let mut bench = Bench::new(EmitterSpec {
        release: 20,
        ..spec()
    });
    bench.away = 750.0;
    assert_eq!(bench.step(1.2), 12);
    bench.away = 1001.0;
    let clock = bench.emitter.clock;
    bench.step(5.0);
    assert_eq!(bench.emitter.clock, clock);
    // One that is switched off runs on however far it is.
    bench.control.active = false;
    bench.step(5.0);
    assert_eq!(bench.emitter.clock, clock + 5.0);
}

#[test]
fn a_rate_of_nothing_holds_everything_back_until_there_is_one() {
    let mut bench = Bench::new(spec());
    bench.control.rate = 0.0;
    assert_eq!(bench.step(5.5), 0);
    bench.control.rate = 1.0;
    assert_eq!(bench.step(0.1), 5);
    // Time spent switched off does not count.
    bench.control.active = false;
    bench.step(3.0);
    bench.control.active = true;
    assert_eq!(bench.step(0.1), 5);
}

#[test]
fn releases_below_nothing_fill_all_there_is() {
    let mut bench = Bench::new(EmitterSpec {
        release: 1,
        roll_off: 2,
        restart_after: 100.0,
        ..spec()
    });
    assert_eq!(bench.step(1.5), 30);
}

#[test]
fn an_emitter_that_falls_off_stops_or_starts_again() {
    let falling = |restarts| EmitterSpec {
        release: 8,
        roll_off: 2,
        restart_after: 1.0,
        restarts,
        rate: 0.1,
        ..spec()
    };
    let mut bench = Bench::new(falling(false));
    assert_eq!(bench.step(0.5), 30);
    bench.step(0.5);
    assert_eq!(bench.control.rate, 0.0);
    assert!(!bench.emitter.awake);
    // Being seen wakes it, but it has nothing to let out.
    bench.draw(true);
    assert!(bench.emitter.awake);
    let mut bench = Bench::new(falling(true));
    bench.step(0.5);
    bench.step(0.5);
    assert_eq!(bench.control.rate, 0.1);
    bench.control.active = false;
    bench.step(0.5);
    assert_eq!(bench.emitter.count(), 30);
}

#[test]
fn particles_take_on_their_speed_by_the_second() {
    let mut bench = Bench::new(EmitterSpec {
        velocity: [0.0, 0.0, 2.0],
        gravity: [0.0, 4.0, 0.0],
        ..spec()
    });
    // A quarter turn: forwards is east.
    bench.axes = Mat3::from_rotation_y(std::f32::consts::FRAC_PI_2);
    bench.control.velocity = 3.0;
    bench.velocity = Vec3::X;
    bench.step(1.5);
    bench.step(0.5);
    let first = |bench: &Bench| bench.emitter.slots[1].as_ref().unwrap().place.as_vec3();
    // The old speed moves it before the new one is found.
    assert!(first(&bench).distance(Vec3::new(3.5, 0.0, 0.0)) < 1e-5);
    bench.step(0.5);
    assert!(first(&bench).distance(Vec3::new(5.25, 1.0, 0.0)) < 1e-5);
}

#[test]
fn particles_start_by_whole_metres_and_end_by_their_life() {
    let mut bench = Bench::new(EmitterSpec {
        most: 400,
        release: 300,
        spread: [1.9, 3.0],
        ..spec()
    });
    bench.step(1.01);
    let places: Vec<_> = bench.emitter.slots.iter().flatten().collect();
    assert!(places.iter().all(|particle| particle.place.x == 0.0));
    for z in [-1.0, 0.0, 1.0] {
        assert!(places.iter().any(|particle| particle.place.z == z));
    }
    assert!(places.iter().all(|of| (0.9..=1.1).contains(&of.size)));
    assert!(places.iter().all(|of| (9.0..=11.0).contains(&of.life)));
    bench.control.active = false;
    bench.step(11.5);
    // Their time is looked at as it was before the step.
    assert!(bench.emitter.count() > 0);
    assert_eq!(bench.step(0.1), 0);
}

#[test]
fn an_emitter_out_of_view_stands_still() {
    let mut bench = Bench::new(spec());
    bench.step(1.5);
    assert!(bench.draw(false).is_empty());
    bench.step(5.0);
    assert_eq!(bench.emitter.clock, 1.5);
    assert_eq!(bench.draw(true).len(), 1);
    bench.step(5.0);
    assert_eq!(bench.emitter.clock, 6.5);
}

#[test]
fn sprites_grow_and_fade() {
    let mut bench = Bench::new(EmitterSpec {
        switches_colour: true,
        ..spec()
    });
    bench.control.tint = [1.0, 0.5, 2.0, 1.0];
    bench.step(1.5);
    bench.control.active = false;
    let first = bench.draw(true)[0];
    assert_eq!(first.colour, [255, 128, 255, 255]);
    assert_eq!(first.uv, [0.0, 0.0, 0.5, 0.5]);
    let life = bench.emitter.slots[1].as_ref().unwrap().life;
    bench.step(life * 0.75);
    let later = bench.draw(true)[0];
    assert_eq!(later.colour, [64, 128, 255, 128]);
    assert!(later.half > 2.4 && later.half < 2.6);
    // Half as solid 100 metres from where there is nothing.
    bench.away = 900.0;
    assert_eq!(bench.draw(true)[0].colour[3], 64);
    bench.away = 1000.0;
    assert!(bench.draw(true).is_empty());
}

#[test]
fn pictures_follow_one_another_while_they_are_drawn() {
    let mut bench = Bench::new(EmitterSpec {
        picture_time: 0.5,
        ..spec()
    });
    bench.step(1.5);
    bench.control.active = false;
    let mut corners = Vec::new();
    for _ in 0..5 {
        bench.step(0.5);
        let [left, top, ..] = bench.draw(true)[0].uv;
        corners.push([left, top]);
    }
    let expected = [[0.5, 0.0], [0.0, 0.5], [0.5, 0.5], [0.0, 0.0], [0.5, 0.0]];
    assert_eq!(corners, expected);
}

#[test]
fn the_newest_are_drawn_first_and_the_last_slot_left_out() {
    let mut bench = Bench::new(EmitterSpec {
        most: 6,
        release: 6,
        ..spec()
    });
    bench.step(1.5);
    // The slot after the last one filled is the first looked at, so they start with the second.
    assert_eq!((bench.emitter.count(), bench.emitter.cursor), (6, 0));
    assert_eq!(bench.draw(true).len(), 6);
    bench.emitter.cursor = 3;
    assert_eq!(bench.draw(true).len(), 5);
}

#[test]
fn what_a_jump_of_the_camera_drops_leaves_no_room() {
    let mut bench = Bench::new(EmitterSpec {
        most: 4,
        release: 4,
        ..spec()
    });
    bench.step(1.5);
    bench.away = 9.0 * 1024.0;
    assert_eq!(bench.step(0.5), 0);
    bench.away = 0.0;
    assert_eq!(bench.step(5.0), 0);
}

#[test]
fn the_wind_blows_where_it_points() {
    let air = Air {
        speed: 10.0,
        direction: std::f32::consts::FRAC_PI_2,
        seconds: 100.0,
    };
    let wind = air.gust(0.0);
    assert!(wind.x > 8.0 && wind.z.abs() < 2.0 && wind.y == 0.0);
    assert_ne!(wind, air.gust(0.065));
    let calm = Air::default();
    assert!(calm.gust(0.0) == Vec3::ZERO);
}
