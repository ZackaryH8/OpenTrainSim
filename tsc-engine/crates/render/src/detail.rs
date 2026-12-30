//! How far away models keep their detail, by the game's view distance setting.

/// The four levels of the game's `DetailViewDistance`. Each has its own factor for the distances
/// that models change their detail at (`cHcGeometry::vf2` 0x18075D1F0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Detail {
    /// Detail goes at three quarters of the distance the model says.
    Low,
    Medium,
    High,
    /// It stays for two thirds more than the model says.
    #[default]
    Highest,
}

impl Detail {
    /// The field of view at which a model's own distances hold, in radians: 75 degrees.
    const PLAIN_FOV: f32 = 1.308_996_9;

    /// What a depth is multiplied by before it is held against a model's distances, seen with this
    /// horizontal field of view in radians. A long lens brings detail back.
    pub(crate) fn scale(self, fov: f32) -> f32 {
        let factor = match self {
            Self::Low => 1.33,
            Self::Medium => 1.1,
            Self::High => 0.85,
            Self::Highest => 0.6,
        };
        factor * fov / Self::PLAIN_FOV
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail_stays_longer_with_a_higher_level_and_a_longer_lens() {
        let plain = 75_f32.to_radians();
        assert!((Detail::Highest.scale(plain) - 0.6).abs() < 1e-6);
        assert!((Detail::Low.scale(plain) - 1.33).abs() < 1e-6);
        assert!((Detail::Highest.scale(plain / 2.0) - 0.3).abs() < 1e-6);
    }
}
