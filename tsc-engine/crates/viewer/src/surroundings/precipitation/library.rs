//! The SilverLining library's rain, sleet and snow. The numbers are those of its code and of the
//! game's `data/SilverLining/SilverLining.config`.

use environment::{Conditions, Falls};
use glam::Vec3;
use render::{Drop, DropKind, DropLight, Precipitation};

use super::pictures::{self, OSCILLATIONS};
use super::{Dice, Step};

/// Metres from the camera between which they are.
const SHELL: [f32; 2] = [5.0, 20.0];

/// Its clock's shortest and longest step, seconds (`precip-min-dt`, `precip-max-dt`).
const STEPS: [f32; 2] = [1.0 / 60.0, 0.05];

/// The part of the wind that rain and sleet take, and flakes for each millimetre of their size.
const DROPS_WIND: f32 = 0.2;
const FLAKES_WIND: f32 = 0.05;

/// The drops of one size.
struct Size {
    count: usize,
    /// Metres a second.
    velocity: Vec3,
    /// Metres.
    width: f32,
    length: f32,
    alpha: f32,
}

#[derive(Debug)]
pub(super) struct Drops {
    /// The places from the camera of rain, sleet and snow, those of one size after another.
    places: [Vec<Vec<Vec3>>; 3],
    dice: Dice,
    /// How bright the pictures of rain are: [`pictures::Pictures::brightness`].
    pub brightness: [[f32; OSCILLATIONS]; 5],
}

impl Default for Drops {
    fn default() -> Self {
        Self {
            places: Default::default(),
            dice: Dice(0x5117),
            brightness: [[1.0; OSCILLATIONS]; 5],
        }
    }
}

/// How fast a drop of `size` millimetres falls, metres a second.
fn fall(size: f32) -> f32 {
    (3.778 * size).powf(0.67)
}

/// How many drops of each of these sizes there are of `most` in all, in `rate` mm an hour.
fn shares<const N: usize>(sizes: [f32; N], rate: f32, most: f32) -> [f32; N] {
    let thinning = -41.0 * rate.powf(-0.21) * 0.001;
    let parts = sizes.map(|size| (thinning * size).exp());
    let all: f32 = parts.iter().sum();
    parts.map(|part| part / all * most * rate / Falls::HEAVIEST)
}

fn rain(rate: f32, wind: Vec3) -> [Size; 9] {
    /// `rain-streak-frame-time`, `rain-streak-brightness` and `rain-max-rendered-particles`.
    const SHUTTER: f32 = 0.016667;
    const BRIGHTNESS: f32 = 2.0;
    const SHOWN: usize = 1500;
    let sizes: [f32; 9] = std::array::from_fn(|i| 1.0 + 0.5 * i as f32);
    let counts = shares(sizes, rate, 30_000.0);
    std::array::from_fn(|i| {
        let (size, down) = (sizes[i], fall(sizes[i]));
        let velocity = wind * DROPS_WIND - Vec3::Y * down;
        Size {
            count: (counts[i] as usize).min(SHOWN),
            velocity,
            width: size * 0.001 * 3.0,
            length: velocity.length() * SHUTTER,
            alpha: 2.0 * size * 0.001 / (down * SHUTTER) * BRIGHTNESS,
        }
    })
}

fn sleet(rate: f32, wind: Vec3) -> [Size; 6] {
    /// `sleet-streak-frame-time` and `sleet-max-rendered-particles`.
    const SHUTTER: f32 = 0.01;
    const SHOWN: usize = 2000;
    let sizes: [f32; 6] = std::array::from_fn(|i| 0.5 + 0.5 * i as f32);
    let counts = shares(sizes, rate, 50_000.0);
    std::array::from_fn(|i| {
        let velocity = wind * DROPS_WIND - Vec3::Y * fall(sizes[i]);
        Size {
            count: (counts[i] as usize).min(SHOWN),
            velocity,
            width: sizes[i] * 0.001 * 2.0,
            length: velocity.length() * SHUTTER,
            alpha: 0.6,
        }
    })
}

fn snow(rate: f32, wet: bool, wind: Vec3) -> [Size; 6] {
    /// `snow-max-rendered-particles` and `snowflake-size-multiplier`.
    const SHOWN: usize = 30_000;
    const FLAKE: f32 = 15.0;
    let sizes: [f32; 6] = std::array::from_fn(|i| 1.0 + i as f32);
    let parts = sizes.map(|size| (size * 0.1).exp());
    let all: f32 = parts.iter().sum();
    let down = if wet { 2.0 } else { 1.0 };
    std::array::from_fn(|i| {
        let count = parts[i] / all * 100_000.0 * rate / Falls::HEAVIEST;
        let side = sizes[i] * 0.001 * FLAKE;
        Size {
            count: (count as usize).min(SHOWN),
            velocity: wind * (FLAKES_WIND * sizes[i]) - Vec3::Y * down,
            width: side,
            length: side,
            alpha: 1.0,
        }
    })
}

/// A place in the shell round the camera.
fn anywhere(dice: &mut Dice) -> Vec3 {
    let [near, far] = SHELL;
    loop {
        let place = (dice.place() * 2.0 - 1.0) * far;
        if (near * near..=far * far).contains(&place.length_squared()) {
            return place;
        }
    }
}

/// Which of the five sets of pictures of rain to use, by how steeply the camera looks down on it.
fn view(forward: Vec3) -> usize {
    let along = forward.dot(Vec3::NEG_Y);
    let passed = |i: &usize| along > (90.0 - 20.0 * *i as f32).to_radians().cos();
    (0..5).rev().find(passed).unwrap_or(0)
}

impl Drops {
    pub fn frame(&mut self, conditions: &Conditions, step: &Step) -> Precipitation {
        let falls = conditions.falls;
        let (sine, cosine) = conditions.wind_direction.sin_cos();
        // Not the way the clouds go: the library turns its axes round for these.
        let wind = Vec3::new(sine, 0.0, -cosine) * conditions.wind_speed;
        let mut found = Precipitation::default();
        let view = view(step.forward);
        if falls.rain > 0.0 {
            let brightness = self.brightness[view];
            for (i, size) in rain(falls.rain, wind).iter().enumerate() {
                let start = self.shown(0, i, size, step, &mut found, OSCILLATIONS);
                for (n, kind) in found.kinds[start..].iter_mut().enumerate() {
                    kind.uv = pictures::rain(view, n);
                    kind.colour = [brightness[n]; 3];
                }
            }
        }
        if falls.snow > 0.0 {
            let flakes = snow(falls.snow, falls.wet_snow, wind);
            for (i, size) in flakes.iter().enumerate() {
                let start = self.shown(2, i, size, step, &mut found, 1);
                // A flake stands upright however it is blown.
                let kind = &mut found.kinds[start];
                kind.ends = [-1.0, 1.0].map(|end| Vec3::Y * (end * size.length / 2.0));
                kind.across = across(Vec3::Y, step.forward) * (size.width / 2.0);
                kind.uv = pictures::SNOW;
                kind.colour = [0.9; 3];
            }
        }
        if falls.sleet > 0.0 {
            for (i, size) in sleet(falls.sleet, wind).iter().enumerate() {
                let start = self.shown(1, i, size, step, &mut found, OSCILLATIONS);
                for (n, kind) in found.kinds[start..].iter_mut().enumerate() {
                    kind.uv = pictures::sleet(n);
                }
            }
        }
        found
    }

    /// Moves the drops of one size and adds them to `found`, as `pictures` kinds with an equal
    /// share each. Returns the number of the first of these.
    fn shown(
        &mut self,
        what: usize,
        class: usize,
        size: &Size,
        step: &Step,
        found: &mut Precipitation,
        pictures: usize,
    ) -> usize {
        let sizes = &mut self.places[what];
        if sizes.len() <= class {
            sizes.resize(class + 1, Vec::new());
        }
        let places = &mut sizes[class];
        let dice = &mut self.dice;
        places.truncate(size.count);
        places.resize_with(size.count, || anywhere(dice));

        let [near, far] = SHELL.map(|radius| radius * radius);
        if step.seconds > 0.0 {
            let by = size.velocity * step.seconds.clamp(STEPS[0], STEPS[1]);
            for place in places.iter_mut() {
                *place -= step.moved;
                *place = if (near..=far).contains(&place.length_squared()) {
                    *place + by
                } else {
                    // Where the camera will be next, if it goes on like this.
                    anywhere(dice) + step.moved
                };
            }
        }

        let start = found.kinds.len();
        let up = -size.velocity.normalize_or(Vec3::NEG_Y);
        found.kinds.extend((0..pictures).map(|_| DropKind {
            ends: [-1.0, 1.0].map(|end| up * (end * size.length / 2.0)),
            across: across(up, step.forward) * (size.width / 2.0),
            alpha: [size.alpha.min(1.0); 2],
            colour: [1.0; 3],
            light: DropLight::Library,
            ..DropKind::default()
        }));
        let count = places.len().max(1);
        found
            .drops
            .extend(places.iter().enumerate().map(|(i, place)| Drop {
                place: place.to_array(),
                kind: (start + i * pictures / count) as u32,
            }));
        start
    }
}

/// To the right of `up` as the camera looks.
fn across(up: Vec3, forward: Vec3) -> Vec3 {
    up.cross(forward).normalize_or(Vec3::X)
}

#[cfg(test)]
mod tests {
    use glam::DVec3;

    use super::*;

    fn step(seconds: f32, moved: Vec3) -> Step {
        Step {
            seconds,
            eye: DVec3::ZERO,
            moved,
            forward: Vec3::Z,
        }
    }

    fn weather(falls: Falls) -> Conditions {
        Conditions {
            falls,
            wind_speed: 13.0,
            ..Conditions::default()
        }
    }

    #[test]
    fn rain_comes_in_nine_sizes() {
        let found = rain(15.0, Vec3::Z * 13.0);
        // As many as are shown of each size.
        assert!(found.iter().all(|size| size.count == 1500));
        assert!((found[0].velocity.y + 2.44).abs() < 0.01);
        assert!((found[8].velocity.y + 7.16).abs() < 0.02);
        assert!((found[8].velocity.z - 2.6).abs() < 1e-4);
        assert!((found[0].alpha - 0.098).abs() < 0.001);
        assert!((found[8].alpha - 0.168).abs() < 0.001);
        assert!((found[8].width - 0.015).abs() < 1e-6);
        // A light shower has fewer.
        let light = rain(3.0, Vec3::ZERO);
        assert!(light.iter().all(|size| (300..=360).contains(&size.count)));
    }

    #[test]
    fn sleet_and_snow() {
        let found = sleet(30.0, Vec3::ZERO);
        assert!(found.iter().all(|size| size.count == 2000));
        assert!((found[0].velocity.y + 1.53).abs() < 0.01);
        assert!((found[5].length - 0.0509).abs() < 0.0005);
        let found = snow(5.0, false, Vec3::Z * 4.0);
        let all: usize = found.iter().map(|size| size.count).sum();
        assert!((16_660..=16_667).contains(&all));
        assert!((found[5].velocity - Vec3::new(0.0, -1.0, 1.2)).length() < 1e-4);
        assert!((found[5].width - 0.09).abs() < 1e-6);
        assert_eq!(snow(5.0, true, Vec3::ZERO)[0].velocity.y, -2.0);
    }

    #[test]
    fn they_stay_in_the_shell_and_fit_the_renderer() {
        let mut drops = Drops::default();
        let falls = Falls {
            rain: 15.0,
            sleet: 6.0,
            snow: 5.0,
            wet_snow: false,
        };
        let conditions = weather(falls);
        for _ in 0..20 {
            drops.frame(&conditions, &step(0.02, Vec3::Z * 0.5));
        }
        let found = drops.frame(&conditions, &step(0.0, Vec3::ZERO));
        assert_eq!(found.kinds.len(), 156);
        assert!(found.kinds.len() <= render::MAX_KINDS);
        for drop in &found.drops {
            let away = Vec3::from(drop.place).length();
            assert!((3.9..=21.1).contains(&away), "{away}");
            assert!((drop.kind as usize) < found.kinds.len());
        }
    }

    #[test]
    fn rain_leans_with_a_fifth_of_the_wind() {
        let falls = Falls {
            rain: 15.0,
            ..Falls::default()
        };
        let found = Drops::default().frame(&weather(falls), &step(0.02, Vec3::ZERO));
        let [low, high] = found.kinds[0].ends;
        let lean = high - low;
        // Its top is where it came from.
        assert!(lean.y > 0.0 && lean.z > 0.0);
        assert!((lean.z / lean.y - 2.6 / 2.44).abs() < 0.01);
    }

    #[test]
    fn looking_down_changes_the_pictures() {
        assert_eq!(view(Vec3::Z), 0);
        assert_eq!(view(Vec3::Y), 0);
        assert_eq!(view(Vec3::new(0.0, -0.5, 0.866)), 1);
        assert_eq!(view(Vec3::NEG_Y), 4);
    }
}
