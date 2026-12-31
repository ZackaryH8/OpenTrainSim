//! Volumes that keep rain and snow out, such as those the core set has for tunnels
//! (`cOcclusionVolumeBlueprint`; spec: `tsc-spec/specs/environment.md`).

use crate::Error;
use crate::types::volume_size;
use crate::view::{View, read};
use crate::weather::is_true;

/// Metres across, up and along of the object in this blueprint file, unless the route says
/// otherwise, if it is such a volume.
pub fn read_shelter(bytes: &[u8]) -> Result<Option<[f32; 3]>, Error> {
    read(bytes, |root| {
        let object = root.expect("cBlueprintLoader")?.object("Blueprint")?;
        let part = |class: &str| {
            let mut parts = object.direct_objects().flat_map(View::direct_objects);
            parts.find(|part| part.class() == class)
        };
        let blocks = part("cOcclusionVolumeComponentBlueprint")
            .is_some_and(|part| is_true(part, "BlocksPrecipitation"));
        Ok(blocks.then(|| part("cVolumeBlueprint").map_or([0.0; 3], volume_size)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(blocks: &str) -> Option<[f32; 3]> {
        let text = format!(
            r#"<cBlueprintLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta" d:version="1.0"><Blueprint>
            <cOcclusionVolumeBlueprint><VolumeComponent><cVolumeBlueprint>
            <Width d:type="sFloat32">10</Width><Height d:type="sFloat32">8</Height>
            <Length d:type="sFloat32">20</Length></cVolumeBlueprint></VolumeComponent>
            <LightOcclusionVolumeComponent><cOcclusionVolumeComponentBlueprint>
            <BlocksPrecipitation d:type="cDeltaString">{blocks}</BlocksPrecipitation>
            </cOcclusionVolumeComponentBlueprint></LightOcclusionVolumeComponent>
            </cOcclusionVolumeBlueprint></Blueprint></cBlueprintLoader>"#
        );
        read_shelter(text.as_bytes()).unwrap()
    }

    #[test]
    fn only_a_volume_that_blocks_is_a_shelter() {
        assert_eq!(volume("eTrue"), Some([10.0, 8.0, 20.0]));
        assert_eq!(volume("eFalse"), None);
    }
}
