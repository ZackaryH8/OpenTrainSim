//! Volumes that keep rain, snow and light out, such as those the core set has for tunnels
//! (`cOcclusionVolumeBlueprint`; spec: `tsc-spec/specs/environment.md`, "Dark tunnels").

use crate::Error;
use crate::types::volume_size;
use crate::view::{View, read};
use crate::weather::is_true;

/// What an occlusion volume does to what is inside it, by its blueprint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OcclusionVolume {
    /// Metres across, up and along, unless the route says otherwise.
    pub size: [f32; 3],
    /// Whether it keeps rain and snow out.
    pub blocks_precipitation: bool,
    /// How dark it is, unless the route says otherwise. `None` if it leaves the light alone.
    pub darkness: Option<Darkness>,
    /// Whether glass and wires stay as bright as outside.
    pub spares_glass: bool,
}

/// How the daylight goes inside a volume.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Darkness {
    /// Over how much of the half width, height and length it sets in, from the sides inwards.
    pub fades: [f32; 3],
    /// What is left of the ambient light in red, green and blue, and how far that replaces
    /// the daylight.
    pub colour: [f32; 4],
}

impl Darkness {
    /// From a component or its blueprint, with the original's values for what it leaves out.
    fn read(view: View) -> Self {
        let fade = |side: &str| view.find_f32(&format!("Fade{side}Percent")).unwrap_or(0.25);
        let colour = view.find("Colour");
        let colour = colour.map(|colour| colour.direct_objects().next().unwrap_or(colour));
        let part = |name, other| colour.and_then(|c| c.find_f32(name)).unwrap_or(other);
        Self {
            fades: ["Width", "Height", "Length"].map(fade),
            colour: [
                part("Red", 0.1),
                part("Green", 0.1),
                part("Blue", 0.1),
                part("Alpha", 1.0),
            ],
        }
    }

    /// What the route saved for an object of its own.
    pub(crate) fn saved(entity: View) -> Option<Self> {
        let mut parts = entity.objects("Component");
        let part = parts.find(|part| part.class() == "cOcclusionVolumeComponent")?;
        part.flag("Saved").then(|| Self::read(part))
    }
}

/// The volume that the object in this blueprint file is, if it is one.
pub fn read_occlusion_volume(bytes: &[u8]) -> Result<Option<OcclusionVolume>, Error> {
    read(bytes, |root| {
        let object = root.expect("cBlueprintLoader")?.object("Blueprint")?;
        let part = |class: &str| {
            let mut parts = object.direct_objects().flat_map(View::direct_objects);
            parts.find(|part| part.class() == class)
        };
        Ok(
            part("cOcclusionVolumeComponentBlueprint").map(|occlusion| OcclusionVolume {
                size: part("cVolumeBlueprint").map_or([0.0; 3], volume_size),
                blocks_precipitation: is_true(occlusion, "BlocksPrecipitation"),
                darkness: is_true(occlusion, "LightOcclusionEnabled")
                    .then(|| Darkness::read(occlusion)),
                spares_glass: is_true(occlusion, "IgnoreForwardShaded"),
            }),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(blocks: &str, darkens: &str) -> OcclusionVolume {
        let text = format!(
            r#"<cBlueprintLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta" d:version="1.0"><Blueprint>
            <cOcclusionVolumeBlueprint><VolumeComponent><cVolumeBlueprint>
            <Width d:type="sFloat32">10</Width><Height d:type="sFloat32">8</Height>
            <Length d:type="sFloat32">20</Length></cVolumeBlueprint></VolumeComponent>
            <LightOcclusionVolumeComponent><cOcclusionVolumeComponentBlueprint>
            <BlocksPrecipitation d:type="cDeltaString">{blocks}</BlocksPrecipitation>
            <LightOcclusionEnabled d:type="cDeltaString">{darkens}</LightOcclusionEnabled>
            <Colour><cHcColour><Red d:type="sFloat32">0</Red><Green d:type="sFloat32">0.5</Green>
            <Blue d:type="sFloat32">0</Blue><Alpha d:type="sFloat32">0.75</Alpha></cHcColour></Colour>
            <FadeWidthPercent d:type="sFloat32">0.125</FadeWidthPercent>
            <FadeLengthPercent d:type="sFloat32">0.5</FadeLengthPercent>
            </cOcclusionVolumeComponentBlueprint></LightOcclusionVolumeComponent>
            </cOcclusionVolumeBlueprint></Blueprint></cBlueprintLoader>"#
        );
        read_occlusion_volume(text.as_bytes()).unwrap().unwrap()
    }

    #[test]
    fn a_volume_blocks_rain_and_light_each_on_its_own() {
        let both = volume("eTrue", "eTrue");
        assert_eq!(both.size, [10.0, 8.0, 20.0]);
        assert!(both.blocks_precipitation && both.darkness.is_some());
        let dry = volume("eTrue", "eFalse");
        assert!(dry.blocks_precipitation && dry.darkness.is_none());
        assert!(!volume("eFalse", "eTrue").blocks_precipitation);
    }

    #[test]
    fn what_a_blueprint_leaves_out_is_as_in_the_original() {
        let darkness = volume("eTrue", "eTrue").darkness.unwrap();
        assert_eq!(darkness.fades, [0.125, 0.25, 0.5]);
        assert_eq!(darkness.colour, [0.0, 0.5, 0.0, 0.75]);
    }
}
