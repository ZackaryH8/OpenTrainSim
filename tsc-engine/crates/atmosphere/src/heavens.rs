//! Where the sun, the moon, the planets and the stars are.

use std::f64::consts::TAU;

use glam::{DMat3, DVec3};

mod planets;

pub use planets::Planet;

/// A place on the earth, degrees north and east.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Place {
    pub latitude: f64,
    pub longitude: f64,
}

/// A date and a clock's time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    /// Seconds since midnight.
    pub seconds: f64,
    /// How many hours the clock is ahead of universal time.
    pub zone: f64,
}

impl Moment {
    /// Days since noon on 1 January 2000, universal time.
    fn days(&self) -> f64 {
        // Counting from March puts the leap day last.
        let early = i32::from(self.month <= 2);
        let year = self.year - early;
        let month = self.month as i32 + 12 * early;
        let century = year.div_euclid(100);
        let leap = 2 - century + century.div_euclid(4);
        let whole = (365.25 * f64::from(year + 4716)).floor()
            + (30.6001 * f64::from(month + 1)).floor()
            + f64::from(self.day as i32 + leap)
            - 1524.5;
        whole - 2_451_545.0 + self.seconds / 86_400.0 - self.zone / 24.0
    }
}

/// The sky's bodies at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Heavens {
    /// Towards the sun and the moon, of length 1.
    pub sun: DVec3,
    pub moon: DVec3,
    /// The moon's age as an angle: 0 new, π full.
    pub phase: f64,
    /// Metres.
    pub moon_distance: f64,
    /// From directions among the stars (x to the spring point, z to the pole, of the year 2000).
    pub stars: DMat3,
    /// Years since 2000.
    pub years: f64,
    pub planets: [Planet; 5],
}

/// The direction at `longitude` and `latitude`, radians.
pub(crate) fn direction(longitude: f64, latitude: f64) -> DVec3 {
    let ((sine, cosine), (up, level)) = (longitude.sin_cos(), latitude.sin_cos());
    DVec3::new(cosine * level, sine * level, up)
}

/// How high a body seems to stand that is `height` up, radians: the air bends its light.
fn refracted(height: f64) -> f64 {
    let degrees = height.to_degrees();
    let slope = height.tan();
    let seconds = if degrees > 85.0 {
        0.0
    } else if degrees >= 5.0 {
        58.1 / slope - 0.07 / slope.powi(3) + 0.000_086 / slope.powi(5)
    } else if degrees >= -0.575 {
        1735.0 + degrees * (-518.2 + degrees * (103.4 + degrees * (-12.79 + degrees * 0.711)))
    } else {
        -20.774 / slope
    };
    height + (seconds / 3600.0).to_radians()
}

/// `towards`, a unit vector, lifted by refraction. The library leaves the moon as it is.
fn lifted(towards: DVec3) -> DVec3 {
    let height = refracted(towards.y.clamp(-1.0, 1.0).asin());
    DVec3::new(towards.x, height.sin(), towards.z).normalize()
}

/// The sun's longitude on the ecliptic, `t` centuries after 2000.
fn sun_longitude(t: f64) -> f64 {
    let anomaly = 6.24 + 628.302 * t;
    4.895_048
        + 628.331_951 * t
        + (0.033_417 - 0.000_084 * t) * anomaly.sin()
        + 0.000_351 * (2.0 * anomaly).sin()
}

/// The moon's longitude, its latitude and its distance in radii of the earth.
fn moon_place(t: f64) -> (f64, f64, f64) {
    let long = 3.8104 + 8399.7091 * t;
    // The moon's and the sun's anomaly, the moon's distance from its node and from the sun.
    let m = 2.3554 + 8328.6911 * t;
    let s = 6.23 + 628.3019 * t;
    let f = 1.628 + 8433.4663 * t;
    let d = 5.1985 + 7771.3772 * t;
    let sines = |terms: &[(f64, f64)]| -> f64 {
        terms.iter().map(|(size, angle)| size * angle.sin()).sum()
    };
    let longitude = long
        + sines(&[
            (0.1098, m),
            (0.0222, 2.0 * d - m),
            (0.0115, 2.0 * d),
            (0.0037, 2.0 * m),
            (-0.0032, s),
            (-0.0020, 2.0 * f),
            (0.0010, 2.0 * d - 2.0 * m),
            (0.0010, 2.0 * d - m - s),
            (0.0009, 2.0 * d + m),
            (0.0008, 2.0 * d - s),
            (0.0007, m - s),
            (-0.0006, d),
            (-0.0005, m + s),
        ]);
    let latitude = sines(&[
        (0.0895, f),
        (0.0049, m + f),
        (0.0048, m - f),
        (0.0030, 2.0 * d - f),
        (0.0010, 2.0 * d + f - m),
        (0.0008, 2.0 * d - f - m),
        (0.0006, 2.0 * d + f),
    ]);
    let parallax = 0.016_593
        + 0.000_904 * m.cos()
        + 0.000_166 * (2.0 * d - m).cos()
        + 0.000_137 * (2.0 * d).cos()
        + 0.000_049 * (2.0 * m).cos()
        + 0.000_015 * (2.0 * d + m).cos()
        + 0.000_009 * (2.0 * d - s).cos();
    (longitude, latitude, 1.0 / parallax)
}

impl Heavens {
    pub fn new(place: Place, moment: &Moment) -> Self {
        /// How far the even time of the heavens runs ahead of universal time, seconds.
        const AHEAD: f64 = 65.0;
        const EARTH: f64 = 6_378_137.0;
        let days = moment.days();
        let universal = days / 36_525.0;
        let t = (days + AHEAD / 86_400.0) / 36_525.0;

        let sidereal = 4.894_961 + 230_121.675_315 * universal + place.longitude.to_radians();
        let latitude = place.latitude.to_radians();
        let (sin, cos) = latitude.sin_cos();
        let (sin_time, cos_time) = sidereal.sin_cos();
        // East, up and north, in directions from the spring point and the pole of the day.
        let level = DMat3::from_cols(
            DVec3::new(-sin_time, cos_time, 0.0),
            DVec3::new(cos * cos_time, cos * sin_time, sin),
            DVec3::new(-sin * cos_time, -sin * sin_time, cos),
        )
        .transpose();
        let tilt = 0.409_093 - 0.000_227 * t;
        let ecliptic = level * DMat3::from_rotation_x(tilt);
        let precession = DMat3::from_rotation_z(0.011_18 * t)
            * DMat3::from_rotation_y(-0.009_72 * t)
            * DMat3::from_rotation_z(0.011_18 * t);

        let sun = sun_longitude(t);
        let (longitude, height, radii) = moon_place(t);
        let moon = ecliptic * direction(longitude, height);
        // The library takes the earth's radius off along the level axis, not the upright one.
        let distance = (moon * radii + DVec3::Z).length() * EARTH;
        Self {
            sun: lifted(ecliptic * direction(sun, 0.0)),
            moon,
            phase: (longitude - sun).rem_euclid(TAU),
            moon_distance: distance,
            stars: level * precession,
            years: days / 365.25,
            planets: planets::all(days, tilt),
        }
    }

    /// How much of the moon is lit, 0 to 1.
    pub fn moon_lit(&self) -> f64 {
        (1.0 - self.phase.cos()) / 2.0
    }

    /// Which of the month's thirty pictures the moon shows, from 1.
    pub fn moon_picture(&self) -> u32 {
        1 + (30.0 * (self.phase / TAU)).floor().clamp(0.0, 29.0) as u32
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const LONDON: Place = Place {
        latitude: 51.5,
        longitude: -0.1,
    };

    pub(crate) fn at(month: u32, day: u32, hour: f64) -> Moment {
        Moment {
            year: 2012,
            month,
            day,
            seconds: hour * 3600.0,
            zone: 0.0,
        }
    }

    /// The places the game's own code gives, with its third axis turned from south to north.
    #[test]
    fn bodies_stand_where_the_game_puts_them() {
        let sydney = Place {
            latitude: -33.9,
            longitude: 151.2,
        };
        let january = Moment {
            year: 2015,
            month: 1,
            day: 15,
            seconds: 36_010.0,
            zone: 10.0,
        };
        let cases = [
            (
                LONDON,
                at(6, 21, 12.0),
                [0.009_216_2, 0.882_415_1, -0.470_381_5],
                [0.369_765_3, 0.786_411_5, -0.494_803_6],
                (0.370_421_7, 392_646.979_8),
            ),
            (
                LONDON,
                at(6, 21, 20.5),
                [-0.733_740_8, -0.028_563, 0.678_828_9],
                [-0.940_938_1, 0.119_250_9, 0.316_882_7],
                (0.441_883_8, 396_683.840_4),
            ),
            (
                sydney,
                january,
                [0.480_768, 0.864_769_7, 0.145_036_4],
                [-0.681_076_2, 0.705_333_1, 0.196_571_7],
                (5.028_915_1, 391_180.272_2),
            ),
        ];
        for (place, moment, sun, moon, (phase, distance)) in cases {
            let found = Heavens::new(place, &moment);
            let near = |a: DVec3, b: [f64; 3]| a.abs_diff_eq(DVec3::from(b), 2e-6);
            assert!(near(found.sun, sun), "{} {sun:?}", found.sun);
            assert!(near(found.moon, moon), "{} {moon:?}", found.moon);
            assert!((found.phase - phase).abs() < 1e-5, "{}", found.phase);
            let off = (found.moon_distance / 1000.0 - distance).abs();
            assert!(off < 0.5, "{}", found.moon_distance);
        }
    }

    #[test]
    fn the_stars_turn_as_in_the_game() {
        let stars = Heavens::new(LONDON, &at(6, 21, 20.5)).stars;
        // Its rows for east, up and south.
        let east = DVec3::new(0.611_163, -0.791_505, -0.000_742);
        let up = DVec3::new(-0.491_774, -0.380_459, 0.783_204);
        let south = DVec3::new(-0.620_192, -0.478_3, -0.621_764);
        assert!(stars.row(0).abs_diff_eq(east, 2e-6), "{}", stars.row(0));
        assert!(stars.row(1).abs_diff_eq(up, 2e-6), "{}", stars.row(1));
        assert!(stars.row(2).abs_diff_eq(-south, 2e-6), "{}", stars.row(2));
    }

    #[test]
    fn the_moons_picture_follows_its_age() {
        let mut heavens = Heavens::new(LONDON, &at(6, 21, 12.0));
        heavens.phase = 0.0;
        assert_eq!(heavens.moon_picture(), 1);
        heavens.phase = TAU / 2.0;
        assert_eq!(heavens.moon_picture(), 16);
        assert!((heavens.moon_lit() - 1.0).abs() < 1e-12);
        heavens.phase = TAU;
        assert_eq!(heavens.moon_picture(), 30);
    }
}
