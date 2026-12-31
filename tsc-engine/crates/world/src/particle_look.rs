//! `cPrecipitationDescription`: how a legacy weather's rain or snow looks.

use crate::view::View;

/// One particle of a weather pattern.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParticleLook {
    /// Left, bottom, right and top of its picture from where it is, metres to the right and up as
    /// the camera sees it.
    pub offset: [f32; 4],
    /// Left, bottom, right and top of its picture.
    pub uv: [f32; 4],
    /// At the top and the bottom, 0 to 1.
    pub alpha: [f32; 2],
    /// `ParticleStreakMultiplier`.
    pub streak: f32,
    /// `TextureID`; empty for none.
    pub texture: String,
}

pub(crate) fn read_look(look: View) -> ParticleLook {
    let pair = |field| {
        let vector = look.find(field);
        ["X", "Y"].map(|axis| {
            vector
                .and_then(|vector| vector.find_f32(axis))
                .unwrap_or_default()
        })
    };
    let [low_x, low_y] = pair("BottomLeftViewSpaceOffset");
    let [high_x, high_y] = pair("TopRightViewSpaceOffset");
    let [left, bottom] = pair("BottomLeftUV");
    let [right, top] = pair("TopRightUV");
    let alpha = |field| (look.find_i32(field).unwrap_or_default() as f32 / 255.0).clamp(0.0, 1.0);
    ParticleLook {
        offset: [low_x, low_y, high_x, high_y],
        uv: [left, bottom, right, top],
        alpha: [alpha("AlphaTop"), alpha("AlphaBottom")],
        streak: look.find_f32("ParticleStreakMultiplier").unwrap_or(1.0),
        texture: look.find_text("TextureID").unwrap_or_default().to_owned(),
    }
}
