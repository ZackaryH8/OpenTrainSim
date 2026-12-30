//! The look of a legacy weather's particles, as it blends (rule 14).

use world::{ParticleLook, WeatherPattern};

use crate::mix;

/// A [`ParticleLook`] at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Look {
    pub size: [f32; 2],
    pub uv: [f32; 4],
    pub alpha: [f32; 2],
    pub streak: f32,
    /// The precipitation type whose description gives the picture.
    pub texture: usize,
}

impl Look {
    /// The look of `pattern`'s precipitation of type `kind`.
    pub(crate) fn of(pattern: &WeatherPattern, kind: i32) -> Self {
        let kind = usize::try_from(kind).unwrap_or_default().min(3);
        let ParticleLook {
            size,
            uv,
            alpha,
            streak,
            ..
        } = pattern.looks[kind];
        Self {
            size,
            uv,
            alpha,
            streak,
            texture: kind,
        }
    }

    /// Numbers go linearly; the picture switches half way.
    pub(crate) fn blend(self, to: Self, weight: f32) -> Self {
        let pick = if weight >= 0.5 { to } else { self };
        Self {
            size: std::array::from_fn(|i| mix(self.size[i], to.size[i], weight)),
            uv: std::array::from_fn(|i| mix(self.uv[i], to.uv[i], weight)),
            alpha: std::array::from_fn(|i| mix(self.alpha[i], to.alpha[i], weight)),
            streak: mix(self.streak, to.streak, weight),
            texture: pick.texture,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_blend_and_the_picture_switches_half_way() {
        let mut pattern = WeatherPattern::default();
        pattern.looks[0].size = [1.0, 1.0];
        pattern.looks[3].size = [3.0, 3.0];
        let (rain, snow) = (Look::of(&pattern, 0), Look::of(&pattern, 3));
        assert_eq!(rain.blend(snow, 0.25).size, [1.5, 1.5]);
        assert_eq!(rain.blend(snow, 0.25).texture, 0);
        assert_eq!(rain.blend(snow, 0.5).texture, 3);
    }
}
