//! The look of a legacy weather's particles, as it blends (rule 14).

use world::{ParticleLook, WeatherPattern};

use crate::mix;

/// A [`ParticleLook`] at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Look {
    /// Left, bottom, right and top, metres to the right and up as the camera sees it.
    pub offset: [f32; 4],
    pub uv: [f32; 4],
    pub alpha: [f32; 2],
    pub streak: f32,
    /// The precipitation type whose description gives the picture, if one does.
    pub texture: Option<usize>,
}

impl Look {
    /// The look of `pattern`'s precipitation of type `kind`.
    pub(crate) fn of(pattern: &WeatherPattern, kind: i32) -> Self {
        let kind = usize::try_from(kind).unwrap_or_default().min(3);
        let ParticleLook {
            offset,
            uv,
            alpha,
            streak,
            ref texture,
        } = pattern.looks[kind];
        Self {
            offset,
            uv,
            alpha,
            streak,
            texture: (!texture.is_empty()).then_some(kind),
        }
    }

    /// Numbers go linearly; the picture switches half way, if there is another.
    pub(crate) fn blend(self, to: Self, weight: f32) -> Self {
        let later = to.texture.filter(|_| weight >= 0.5);
        Self {
            offset: std::array::from_fn(|i| mix(self.offset[i], to.offset[i], weight)),
            uv: std::array::from_fn(|i| mix(self.uv[i], to.uv[i], weight)),
            alpha: std::array::from_fn(|i| mix(self.alpha[i], to.alpha[i], weight)),
            streak: mix(self.streak, to.streak, weight),
            texture: later.or(self.texture),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_blend_and_the_picture_switches_half_way() {
        let mut pattern = WeatherPattern::default();
        pattern.looks[0].offset = [-1.0, 0.0, 1.0, 1.0];
        pattern.looks[3].offset = [-3.0, 0.0, 3.0, 3.0];
        pattern.looks[0].texture = "rain".to_owned();
        pattern.looks[3].texture = "snow".to_owned();
        let (rain, snow) = (Look::of(&pattern, 0), Look::of(&pattern, 3));
        assert_eq!(rain.blend(snow, 0.25).offset, [-1.5, 0.0, 1.5, 1.5]);
        assert_eq!(rain.blend(snow, 0.25).texture, Some(0));
        assert_eq!(rain.blend(snow, 0.5).texture, Some(3));
        // One without a picture leaves the last one's.
        let none = Look::of(&WeatherPattern::default(), 1);
        assert_eq!(rain.blend(none, 0.75).texture, Some(0));
    }
}
