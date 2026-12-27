//! The route's map projection: where a longitude and latitude are on the route.
//!
//! Spec: `formats/xml-files.md`, "Map projection". Every route uses universal transverse
//! Mercator on the WGS-84 ellipsoid; the route's own zero is `MapOffset` in it.

use crate::Error;
use crate::view::View;

/// WGS-84 as the game has it: the radius at the equator, metres, and the eccentricity squared.
const RADIUS: f64 = 6_378_137.0;
const E2: f64 = 0.006_694_38;
/// The scale along the middle of a zone.
const SCALE: f64 = 0.9996;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapProjection {
    /// The zone of 6 degrees, from 1 at 180 degrees west.
    pub zone: i32,
    /// Easting and northing of the route's zero, metres. Eastings count from the middle of the
    /// zone, not 500 km west of it.
    pub offset: [f64; 2],
}

impl MapProjection {
    pub(crate) fn read(projection: View) -> Result<Self, Error> {
        let offset = projection.object("MapOffset")?;
        Ok(Self {
            zone: projection.i32("ZoneNumber")?,
            offset: [offset.f64("Easting")?, offset.f64("Northing")?],
        })
    }

    /// X and Z on the route, metres, of a longitude and latitude in degrees.
    pub fn place(&self, longitude: f64, latitude: f64) -> [f64; 2] {
        let [east, north] = transverse_mercator(longitude, latitude, self.zone);
        [east - self.offset[0], north - self.offset[1]]
    }
}

/// Metres east of the middle of `zone` and north of the equator (Snyder, "Map projections: a
/// working manual", equations 8-9 to 8-15 and 3-21).
fn transverse_mercator(longitude: f64, latitude: f64, zone: i32) -> [f64; 2] {
    let phi = latitude.to_radians();
    let middle = f64::from(6 * zone - 183);
    let longitude = (longitude + 180.0).rem_euclid(360.0) - 180.0;
    let ep2 = E2 / (1.0 - E2);
    let n = RADIUS / (1.0 - E2 * phi.sin().powi(2)).sqrt();
    let t = phi.tan().powi(2);
    let c = ep2 * phi.cos().powi(2);
    let a = phi.cos() * (longitude - middle).to_radians();
    // The length of the meridian from the equator.
    let m = RADIUS
        * ((1.0 - E2 / 4.0 - 3.0 * E2.powi(2) / 64.0 - 5.0 * E2.powi(3) / 256.0) * phi
            - (3.0 * E2 / 8.0 + 3.0 * E2.powi(2) / 32.0 + 45.0 * E2.powi(3) / 1024.0)
                * (2.0 * phi).sin()
            + (15.0 * E2.powi(2) / 256.0 + 45.0 * E2.powi(3) / 1024.0) * (4.0 * phi).sin()
            - 35.0 * E2.powi(3) / 3072.0 * (6.0 * phi).sin());
    let east = a
        + (1.0 - t + c) * a.powi(3) / 6.0
        + (5.0 - 18.0 * t + t * t + 72.0 * c - 58.0 * ep2) * a.powi(5) / 120.0;
    let north = a.powi(2) / 2.0
        + (5.0 - t + 9.0 * c + 4.0 * c * c) * a.powi(4) / 24.0
        + (61.0 - 58.0 * t + t * t + 600.0 * c - 330.0 * ep2) * a.powi(6) / 720.0;
    [SCALE * n * east, SCALE * (m + n * phi.tan() * north)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agrees_with_the_usual_worked_example() {
        // Snyder's example is on Clarke 1866, so this is the CN Tower on WGS-84:
        // 17T 630084 m E, 4833438 m N, with 500 km added to the easting.
        let [east, north] = transverse_mercator(-79.387_139, 43.642_567, 17);
        assert!((east - 130_084.0).abs() < 1.5, "{east}");
        assert!((north - 4_833_438.0).abs() < 1.5, "{north}");
    }

    #[test]
    fn the_origin_of_a_route_is_its_zero() {
        // The Oxford to Paddington route's own numbers.
        let projection = MapProjection {
            zone: 30,
            offset: [195_315.0, 5.711_21e6],
        };
        let [x, z] = projection.place(-0.1848, 51.5182);
        assert!(x.abs() < 10.0 && z.abs() < 10.0, "{x} {z}");
    }
}
