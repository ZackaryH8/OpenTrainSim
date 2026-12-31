//! How the wind turns the cloud layers of the sky dome.

use std::f32::consts::TAU;

use glam::Mat3;
use saves::Archive;
use world::{CloudLayer, CloudType, SilverLiningType};

use crate::mix;

/// Radians a layer turns for each metre of a legacy weather's wind (rules 33 and 34).
const RATE: f32 = 0.003;

/// How fast the wispy layer of the core set's dome goes by overhead, radians a second, for each
/// radian a second it turns. It is a ball of radius 94 whose middle is 80 below the camera, drawn
/// 16 times as wide and 8 times as high (rule 28): only its cap shows, close above the camera.
const WISPY_OVERHEAD: f32 = overhead(94.0);

/// The same for the storm layer, of radius 100.
const STORM_OVERHEAD: f32 = overhead(100.0);

const fn overhead(radius: f32) -> f32 {
    (16.0 * radius) / (8.0 * (radius - 80.0))
}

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

    /// Of the dome that stands in for the clouds of a SilverLining weather. The library moves a
    /// cloud layer in a straight line by the wind at its altitude, in metres a second (spec:
    /// silverlining, "Cloud motion"), so the dome turns as fast as makes its clouds go by overhead
    /// like the lowest layer. The rule of the legacy dome would be far too fast: its weathers have
    /// winds of 0 to 3.5, these of 2 to 25. The library's clouds also go the other way for the same
    /// direction (ASSUMPTION(Q143): read from its code, not seen).
    ///
    /// `camera` is the camera's height, metres. Without a layer above it the stand-in's clouds stay
    /// where they are.
    pub(crate) fn silver_lining(kind: &SilverLiningType, camera: f32) -> Self {
        // The library draws these two, when infinite, without moving them.
        let moves = |layer: &&CloudLayer| {
            let still = [CloudType::Cirrocumulus, CloudType::CirrusFibratus];
            !(layer.infinite && still.contains(&layer.cloud_type))
        };
        let heights = kind.layers.iter().filter(moves);
        let heights = heights.map(|layer| layer.base_altitude);
        let Some(height) = heights.filter(|&up| up > camera).min_by(f32::total_cmp) else {
            return Self::default();
        };
        let [from, to] = kind.wind_altitude;
        if !(from..to).contains(&height) {
            return Self::default();
        }
        let seen = -kind.wind_speed / (height - camera);
        Self {
            high: seen / WISPY_OVERHEAD,
            storm: seen / STORM_OVERHEAD,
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
    use glam::{Mat4, Vec3};
    use world::CloudLayer;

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

    /// How fast the top of a layer of `radius` goes by, radians a second, placed as rule 28 says.
    fn seen(radius: f32, rate: f32) -> f32 {
        let dome = Mat4::from_scale(Vec3::new(16.0, 8.0, 16.0))
            * Mat4::from_translation(Vec3::new(0.0, -80.0, 0.0));
        let step = 0.01;
        let turned = Mat4::from_rotation_x(rate * step);
        let top = (dome * turned).transform_point3(Vec3::Y * radius);
        (top.z / top.y).atan() / step
    }

    /// The Munich-Garmisch route's `3D cloudy`.
    fn cloudy() -> SilverLiningType {
        let layer = |base_altitude| CloudLayer {
            base_altitude,
            ..Default::default()
        };
        SilverLiningType {
            wind_speed: 10.0,
            wind_altitude: [0.0, 5000.0],
            layers: vec![layer(4200.0), layer(1000.0)],
            ..Default::default()
        }
    }

    #[test]
    fn silver_lining_clouds_go_by_like_the_lowest_layer() {
        // 10 m/s at 1000 m.
        let rate = TurnRate::silver_lining(&cloudy(), 0.0);
        assert!((seen(94.0, rate.high) + 0.01).abs() < 1e-4);
        assert!((seen(100.0, rate.storm) + 0.01).abs() < 1e-4);
        // Twice as fast from half as far below.
        let near = TurnRate::silver_lining(&cloudy(), 500.0);
        assert!((near.high - 2.0 * rate.high).abs() < 1e-6);
        // The legacy rule would have them race by at 23 degrees a second.
        let legacy = TurnRate::legacy(10.0);
        assert!((seen(94.0, legacy.high).to_degrees() - 23.0).abs() < 0.5);
    }

    #[test]
    fn silver_lining_clouds_go_against_the_legacy_way() {
        for direction in [0.0_f32, 1.2, 3.1] {
            let mut drift = CloudDrift::default();
            drift.advance(1.0, direction, TurnRate::silver_lining(&cloudy(), 0.0));
            let top = drift.high() * Vec3::Y;
            let went = Vec3::new(top.x, 0.0, top.z).normalize();
            let expected = Vec3::new(-direction.sin(), 0.0, direction.cos());
            assert!(went.abs_diff_eq(expected, 1e-2), "{went} {expected}");
        }
        // With the shipped direction of 180 degrees the storm layer goes the same way.
        let mut drift = CloudDrift::default();
        drift.advance(
            1.0,
            std::f32::consts::PI,
            TurnRate::silver_lining(&cloudy(), 0.0),
        );
        assert!((drift.high() * Vec3::Y).z < 0.0);
        assert!((drift.storm() * Vec3::Y).z < 0.0);
    }

    #[test]
    fn still_layers_do_not_set_the_pace() {
        let mut kind = cloudy();
        kind.layers[1].infinite = true;
        kind.layers[1].cloud_type = CloudType::CirrusFibratus;
        let rate = TurnRate::silver_lining(&kind, 0.0);
        assert!((seen(94.0, rate.high) + 10.0 / 4200.0).abs() < 1e-4);
    }

    #[test]
    fn silver_lining_clouds_need_a_layer_in_the_wind() {
        let mut clear = cloudy();
        clear.layers.clear();
        assert_eq!(TurnRate::silver_lining(&clear, 0.0), TurnRate::default());
        let mut above = cloudy();
        above.wind_altitude = [0.0, 500.0];
        assert_eq!(TurnRate::silver_lining(&above, 0.0), TurnRate::default());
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
