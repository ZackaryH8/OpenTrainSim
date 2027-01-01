//! The sky: a dome of two colours with a glare round the sun, the sun and moon, and three turning
//! cloud layers (spec: `tsc-spec/specs/environment.md`, "The sky dome").
//!
//! It is drawn round the camera behind everything, after the solid surfaces, so that only what
//! they leave open costs anything.

use glam::{Mat3, Mat4, Vec3};

pub(crate) use draw::{SkyMeshes, SkyPipelines};
pub(crate) use open::{Backdrops, OpenSkyParts};
pub use open::{OpenSky, OpenSkyArt, Star};

mod draw;
mod open;

/// The sky of one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
#[expect(clippy::large_enum_variant, reason = "there is one for each frame")]
pub enum Sky {
    Dome(Dome),
    /// One worked out from the sun and the air.
    Open(OpenSky),
}

/// A sky painted on a dome.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dome {
    pub upper: [f32; 3],
    pub lower: [f32; 3],
    pub glare: [f32; 3],
    pub glare_amount: f32,
    /// How high up the dome, in the model's units, the upper colour is reached.
    pub gradient_height: f32,
    pub cloud: [f32; 3],
    /// Towards the sun and the moon.
    pub sun: Vec3,
    pub moon: Vec3,
    /// How solid the wispy, thick and storm layers are.
    pub cloud_alphas: [f32; 3],
    /// How the wispy and thick layers, and the storm layer, have turned.
    pub high_turn: Mat3,
    pub storm_turn: Mat3,
    /// How far into the sky the fog reaches, 0 to 1.
    pub fog_amount: f32,
}

/// What a frame draws behind everything.
#[derive(Clone, Copy)]
pub(crate) enum Behind<'a> {
    Dome(&'a SkyMeshes, &'a Dome),
    /// With the group that has the picture of the clouds.
    Open(&'a OpenSkyParts, &'a OpenSky, Option<&'a wgpu::BindGroup>),
}

/// The sun or the moon.
#[derive(Debug, Clone, PartialEq)]
pub struct SkySprite {
    pub texture: assets::Texture,
    /// How far from the camera it is drawn.
    pub radius: f32,
    /// Half its width and height there.
    pub half_size: f32,
}

/// The nodes of the dome's model that are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layer {
    Dome,
    Storm,
    Thick,
    Wispy,
}

impl Layer {
    pub(crate) const ALL: [Self; 4] = [Self::Dome, Self::Storm, Self::Thick, Self::Wispy];

    /// The name of its node.
    fn node(self) -> &'static str {
        match self {
            Self::Dome => "skyhack",
            Self::Storm => "cloud_storm",
            Self::Thick => "cloud_thick",
            Self::Wispy => "cloud_wispy",
        }
    }
}

/// How much larger than its model the dome is, along X, Y and Z.
const SCALE: Vec3 = Vec3::new(16.0, 8.0, 16.0);

/// From a layer's mesh to positions relative to the camera. `nodes` are the local matrices from
/// the layer's node up to the root.
fn placed(nodes: &[Mat4], turn: Mat3) -> Mat4 {
    let chain = nodes.iter().rev().copied();
    Mat4::from_scale(SCALE) * chain.product::<Mat4>() * Mat4::from_mat3(turn)
}

/// The turn `sky` gives a layer's mesh.
fn turn(sky: &Dome, layer: Layer) -> Mat3 {
    match layer {
        Layer::Dome => Mat3::IDENTITY,
        Layer::Storm => sky.storm_turn,
        Layer::Thick | Layer::Wispy => sky.high_turn,
    }
}

/// Checks a shader, and gives the size of one of its structures.
#[cfg(test)]
pub(crate) fn validated_size(source: &str, name: &str) -> usize {
    use wgpu::naga;
    let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|error| {
        panic!("{}", error.emit_to_string(source));
    });
    let flags = naga::valid::ValidationFlags::all();
    let mut validator = naga::valid::Validator::new(flags, naga::valid::Capabilities::all());
    if let Err(error) = validator.validate(&module) {
        panic!("{}", error.emit_to_string(source));
    }
    let named = |(_, ty): &(_, &naga::Type)| ty.name.as_deref() == Some(name);
    let found = module.types.iter().find(named);
    found.unwrap().1.inner.size(module.to_ctx()) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_turns_inside_its_nodes() {
        let root = Mat4::from_translation(Vec3::new(0.0, 6.0, 0.0));
        let child = Mat4::from_translation(Vec3::new(0.0, -86.0, 0.0));
        let turn = Mat3::from_rotation_x(std::f32::consts::FRAC_PI_2);
        // The mesh's up turns to north, then drops with the nodes and grows with the dome.
        let at = placed(&[child, root], turn).transform_point3(Vec3::new(0.0, 100.0, 0.0));
        assert!(at.abs_diff_eq(Vec3::new(0.0, -640.0, 1600.0), 1e-2), "{at}");
    }
}
