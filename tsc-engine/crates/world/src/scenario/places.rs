//! The things on the map that a scenario has given names, for its script's camera calls.
//!
//! Spec: `scenarios.md`, "Named objects and placed cameras".

use std::collections::HashMap;

use super::Scenario;
use crate::types::Placement;
use crate::view::{View, read_records};
use crate::{Entity, Error, Guid};

/// An object a scenario's script can name.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// `None` for one that stands nowhere.
    pub placement: Option<Placement>,
    /// Where a placed camera goes, in order. Empty for anything that is not a camera.
    pub shots: Vec<Shot>,
}

/// One place of a camera's path.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    pub placement: Placement,
    /// How long the camera takes from here to the next place, or stays at the last.
    pub seconds: f32,
    /// Degrees across.
    pub fov: f32,
}

impl Scenario {
    /// The objects the scenario has placed and named, by name.
    pub fn places(&self) -> Result<HashMap<String, Place>, Error> {
        let mut found = HashMap::new();
        if self.properties.named.is_empty() {
            return Ok(found);
        }
        for tile in self.scenery_tiles()? {
            let places = self.load_scenery(tile, read_places)?;
            for (id, place) in places.into_iter().flatten() {
                let named = self.properties.named.iter();
                let named = named.filter(|(_, of)| *of == id);
                found.extend(named.map(|(name, _)| (name.clone(), place.clone())));
            }
        }
        Ok(found)
    }
}

fn read_places(bytes: &[u8]) -> Result<Vec<(Guid, Place)>, Error> {
    read_records(bytes, |object: View| {
        let entity = Entity::read(object)?;
        let mut parts = object.objects("Component");
        let camera = parts.find(|part| part.class() == "cCinematicCameraUpdate");
        let shots = camera.map(|camera| camera.objects("CameraLocn").map(read_shot).collect());
        let place = Place {
            placement: entity.placement,
            shots: shots.transpose()?.unwrap_or_default(),
        };
        Ok((entity.id, place))
    })
}

fn read_shot(shot: View) -> Result<Shot, Error> {
    Ok(Shot {
        placement: Placement::from_matrix(shot.object("PosOri")?)?,
        seconds: shot.find_i32("SecsOffset").unwrap_or_default() as f32,
        fov: shot.f32("Fov")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{entity, far_vector, floats, records};

    #[test]
    fn a_camera_keeps_its_path() {
        let matrix = |x: f32| {
            format!(
                r#"<cFarMatrix><Height d:type="sFloat32">70</Height>{}{}{}
                <RFarPosition>{}</RFarPosition></cFarMatrix>"#,
                floats("RXAxis", &[1.0, 0.0, 0.0, 0.0]),
                floats("RYAxis", &[0.0, 1.0, 0.0, 0.0]),
                floats("RZAxis", &[0.0, 0.0, 1.0, 0.0]),
                far_vector([1, 2], [x, 5.0]),
            )
        };
        let shot = |seconds: i32, x: f32| {
            format!(
                r#"<cCinematicCameraUpdate-sCameraLocn><Fov d:type="sFloat32">65</Fov>
                <SecsOffset d:type="sInt32">{seconds}</SecsOffset><PosOri>{}</PosOri>
                </cCinematicCameraUpdate-sCameraLocn>"#,
                matrix(x)
            )
        };
        let xml = records(&entity(&format!(
            "<cPosOri><RFarMatrix>{}</RFarMatrix></cPosOri>
            <cCinematicCameraUpdate><CameraLocn>{}{}</CameraLocn></cCinematicCameraUpdate>",
            matrix(3.0),
            shot(2, 10.0),
            shot(15, 20.0),
        )));
        let places = read_places(xml.as_bytes()).unwrap();
        let [(id, place)] = &places[..] else {
            panic!("{places:?}")
        };
        assert_eq!(*id, Guid([5, 0]));
        assert!(place.placement.is_some());
        let shots: Vec<_> = place.shots.iter().map(|s| (s.seconds, s.fov)).collect();
        assert_eq!(shots, [(2.0, 65.0), (15.0, 65.0)]);
        assert_eq!(place.shots[1].placement.height, 70.0);
    }
}
