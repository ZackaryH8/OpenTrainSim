//! How the wind turns the cloud layers of the sky dome.

use std::f32::consts::TAU;

use glam::Mat3;
use saves::Archive;

use crate::mix;

/// Radians a layer turns for each metre of a legacy weather's wind (rules 33 and 34).
const RATE: f32 = 0.003;

/// How fast the wind turns the cloud layers, radians a second. Less than 0 turns them against it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TurnRate {
    /// The wispy and thick layers.
    pub high: f32,
    pub storm: f32,
}

impl TurnRate {
    /// Of a legacy weather with the wind `speed`.
    pub(crate) fn legacy(speed: f32) -> Self {
        let rate = speed * RATE;
        Self {
            high: rate,
            storm: rate,
        }
    }

    pub(crate) fn blend(self, to: Self, weight: f32) -> Self {
        Self {
            high: mix(self.high, to.high, weight),
            storm: mix(self.storm, to.storm, weight),
        }
    }
}

/// How far the cloud layers have turned. The wispy and thick layers turn together, about the two
/// level axes as the wind blows; the storm layer rolls about the east-west axis alone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CloudDrift {
    high: Mat3,
    storm: f32,
}

impl Default for CloudDrift {
    fn default() -> Self {
        Self {
            high: Mat3::IDENTITY,
            storm: 0.0,
        }
    }
}

impl CloudDrift {
    /// Lets `seconds` pass with the wind towards `direction`, radians, turning the layers at `rate`.
    pub fn advance(&mut self, seconds: f32, direction: f32, rate: TurnRate) {
        let gone = seconds * rate.high;
        let (sine, cosine) = direction.sin_cos();
        // Each step is added after what has turned already, the Z turn first.
        let step = Mat3::from_rotation_x(-cosine * gone) * Mat3::from_rotation_z(-sine * gone);
        self.high = step * self.high;
        // Many small steps would let it stop being a rotation.
        let x = self.high.x_axis.normalize();
        let y = self.high.y_axis.reject_from_normalized(x).normalize();
        self.high = Mat3::from_cols(x, y, x.cross(y));
        self.storm = (self.storm + seconds * rate.storm).rem_euclid(TAU);
    }

    /// Saves how far the layers have turned, or puts it back. A save without it, or with
    /// something that is no turn, starts them unturned.
    pub fn keep(&mut self, archive: &mut Archive) {
        let mut high = if archive.is_reading() {
            [f32::NAN; 9]
        } else {
            self.high.to_cols_array()
        };
        for (index, value) in high.iter_mut().enumerate() {
            archive.value(&format!("high{index}"), value);
        }
        let mut storm = if archive.is_reading() {
            f32::NAN
        } else {
            self.storm
        };
        archive.value("storm", &mut storm);
        if archive.is_reading() {
            let high = Mat3::from_cols_array(&high);
            let turns = (high.transpose() * high).abs_diff_eq(Mat3::IDENTITY, 1e-3)
                && high.determinant() > 0.0;
            self.high = if turns { high } else { Mat3::IDENTITY };
            self.storm = if storm.is_finite() { storm } else { 0.0 };
        }
    }

    /// The turn of the wispy and thick layers, applied to their meshes before anything else.
    pub fn high(&self) -> Mat3 {
        self.high
    }

    /// The turn of the storm layer.
    pub fn storm(&self) -> Mat3 {
        Mat3::from_rotation_x(self.storm)
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        a.abs_diff_eq(b, 1e-4)
    }

    #[test]
    fn a_northward_wind_turns_about_the_east_west_axis() {
        let mut drift = CloudDrift::default();
        for _ in 0..100 {
            drift.advance(1.0, 0.0, TurnRate::legacy(5.0));
        }
        // 100 s at 5 m/s: 1.5 radians.
        let expected = Mat3::from_rotation_x(-1.5) * Vec3::Y;
        assert!(close(drift.high() * Vec3::Y, expected));
        assert!(close(
            drift.storm() * Vec3::Y,
            Mat3::from_rotation_x(1.5) * Vec3::Y
        ));
    }

    #[test]
    fn still_air_leaves_them_where_they_are() {
        let mut drift = CloudDrift::default();
        drift.advance(10.0, 1.0, TurnRate::legacy(0.0));
        assert_eq!(drift, CloudDrift::default());
    }

    #[test]
    fn the_turn_is_saved() {
        let mut from = CloudDrift::default();
        from.advance(100.0, 1.0, TurnRate::legacy(5.0));
        from.advance(30.0, 2.5, TurnRate::legacy(8.0));
        let mut to = CloudDrift::default();
        let (saved, again) = saves::transfer(&mut from, &mut to, CloudDrift::keep);
        assert_eq!(saved, again);
        assert_eq!(from, to);
    }

    #[test]
    fn a_save_without_a_turn_leaves_the_layers_unturned() {
        let empty = Archive::writer().into_text();
        let nonsense = format!("{empty}high0=7\nstorm=NaN\n");
        for text in [empty, nonsense] {
            let mut drift = CloudDrift::default();
            drift.advance(100.0, 1.0, TurnRate::legacy(5.0));
            drift.keep(&mut Archive::read(&text).unwrap());
            assert_eq!(drift, CloudDrift::default(), "{text}");
        }
    }
}
