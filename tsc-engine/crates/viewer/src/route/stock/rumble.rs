//! The unevenness of the line (spec: consist, "Ride quality"): where a track has a ride
//! quality, each axle's place on it is knocked sideways and rolled by a noise laid out from the
//! origin tile, so it lies differently on the land once the camera has moved that tile.

use glam::DVec3;
use world::{PropertyKind, TrackFollower};

use super::super::{Properties, Rules};

/// Noise cells a metre.
const PER_METRE: f64 = 0.06;
/// A `LineUnevenness` this small does nothing.
const LEAST: f32 = 0.01;
/// What the noise times `LineUnevenness` is divided by.
const SCALE: f32 = 4000.0;
/// Metres along the world's X for each unit of bump.
const SHIFT: f64 = 2.5;
/// Radians of roll for each unit of bump.
const ROLL: f32 = -0.6;

/// What the noise is drawn from, the same on every run.
const TABLE: [u8; 256] = table();

const fn table() -> [u8; 256] {
    let mut table = [0; 256];
    let mut state = 0_u32;
    let mut at = 0;
    while at < 256 {
        state = state.wrapping_mul(0x0019_660D).wrapping_add(0x3C6E_F35F);
        table[at] = (state >> 4) as u8;
        at += 1;
    }
    table
}

/// Two-dimensional gradient noise, about -1 to 1, with the four diagonals as gradients.
fn noise(x: f64, y: f64) -> f32 {
    let entry = |at: usize| usize::from(TABLE[at % 256]);
    let (cell_x, cell_y) = (x.floor(), y.floor());
    let (x, y) = ((x - cell_x) as f32, (y - cell_y) as f32);
    // The low byte, also of a cell below zero.
    let (cell_x, cell_y) = (
        usize::from(cell_x as i64 as u8),
        usize::from(cell_y as i64 as u8),
    );
    let corner = |across: usize, up: usize| {
        let hash = entry(entry(cell_x + across) + cell_y + up);
        let (dx, dy) = (x - across as f32, y - up as f32);
        let dx = if hash & 2 == 0 { dx } else { -dx };
        let dy = if hash & 1 == 0 { dy } else { -dy };
        dx + dy
    };
    let fade = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let mix = |a: f32, b: f32, share: f32| a + (b - a) * share;
    let low = mix(corner(0, 0), corner(1, 0), fade(x));
    let high = mix(corner(0, 1), corner(1, 1), fade(x));
    mix(low, high, fade(y))
}

/// The `LineUnevenness` of the track here: what is laid on it, or else what the track rules at
/// the start of the ribbon give.
pub(super) fn unevenness(properties: &Properties, rules: &Rules, place: &TrackFollower) -> f32 {
    let along = || properties.get(&place.ribbon).into_iter().flatten();
    let laid = along()
        .filter(|p| p.from <= place.at && place.at <= p.to)
        .find_map(|p| match p.kind {
            PropertyKind::RideQuality(value) => Some(value),
            _ => None,
        });
    laid.unwrap_or_else(|| {
        along()
            .filter(|p| p.from <= 0.0)
            .find_map(|p| match &p.kind {
                PropertyKind::TrackRule(Some(id)) => rules.get(id),
                _ => None,
            })
            .map_or(0.0, |rules| rules.ride_quality)
    })
}

/// How far an axle at `position` is knocked: what to add to its place, and to its cant. `origin`
/// is the X and Z the noise is measured from.
pub(super) fn knock(position: DVec3, origin: [f64; 2], unevenness: f32) -> (DVec3, f32) {
    if unevenness <= LEAST {
        return (DVec3::ZERO, 0.0);
    }
    let [x, z] = [position.x - origin[0], position.z - origin[1]];
    let bump = noise(x * PER_METRE, z * PER_METRE) * unevenness / SCALE;
    (DVec3::X * (SHIFT * f64::from(bump)), ROLL * bump)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_the_games() {
        // The first two steps of the generator from 0: 0x3C6EF35F and 0x47502932.
        assert_eq!(TABLE[..2], [0x35, 0x93]);
    }

    #[test]
    fn noise_is_smooth_bounded_and_nothing_on_the_corners() {
        assert_eq!(noise(3.0, -7.0), 0.0);
        let mut most: f32 = 0.0;
        let mut last = noise(-20.0, 5.3);
        for step in 1..4000 {
            let value = noise(-20.0 + f64::from(step) * 0.01, 5.3);
            assert!((value - last).abs() < 0.05, "a jump at {step}");
            most = most.max(value.abs());
            last = value;
        }
        assert!(most > 0.3 && most <= 1.0, "{most}");
    }

    #[test]
    fn rougher_track_knocks_harder_and_smooth_track_not_at_all() {
        let at = DVec3::new(105.0, 0.0, 42.0);
        assert_eq!(knock(at, [0.0; 2], 0.0), (DVec3::ZERO, 0.0));
        let (four, roll) = knock(at, [0.0; 2], 4.0);
        let (eight, _) = knock(at, [0.0; 2], 8.0);
        assert!(four.x != 0.0 && (eight.x - 2.0 * four.x).abs() < 1e-9);
        assert!((f64::from(roll) * 2.5 + four.x * 0.6).abs() < 1e-7);
    }

    #[test]
    fn the_noise_moves_with_the_origin() {
        let at = DVec3::new(1105.0, 0.0, 42.0);
        let moved = knock(at, [1024.0, 0.0], 4.0);
        assert_eq!(moved, knock(at - DVec3::X * 1024.0, [0.0; 2], 4.0));
        assert_ne!(moved, knock(at, [0.0; 2], 4.0));
    }
}
