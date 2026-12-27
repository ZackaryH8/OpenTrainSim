//! How the wind turns the cloud layers of the sky dome.

use std::f32::consts::TAU;

use glam::Mat3;

/// Radians a layer turns for each metre of wind.
const RATE: f32 = 0.003;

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
    /// Lets `seconds` pass with the wind `speed` towards `direction`, radians.
    pub fn advance(&mut self, seconds: f32, direction: f32, speed: f32) {
        let gone = seconds * speed * RATE;
        let (sine, cosine) = direction.sin_cos();
        // Each step is added after what has turned already, the Z turn first.
        let step = Mat3::from_rotation_x(-cosine * gone) * Mat3::from_rotation_z(-sine * gone);
        self.high = step * self.high;
        // Many small steps would let it stop being a rotation.
        let x = self.high.x_axis.normalize();
        let y = self.high.y_axis.reject_from_normalized(x).normalize();
        self.high = Mat3::from_cols(x, y, x.cross(y));
        self.storm = (self.storm + gone).rem_euclid(TAU);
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
            drift.advance(1.0, 0.0, 5.0);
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
        drift.advance(10.0, 1.0, 0.0);
        assert_eq!(drift, CloudDrift::default());
    }
}
