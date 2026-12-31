//! Holes that a route cuts into its ground, for underpasses, tunnels and water below it
//! (`cTunnelComponent`; spec: `tsc-spec/specs/terrain.md`, "Holes").

use crate::view::{View, read_records};
use crate::{Error, Placement};

/// A rectangle without ground. How high it lies does not count.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundHole {
    /// In order around it, metres east and north of the route's origin.
    pub corners: [[f64; 2]; 4],
}

impl GroundHole {
    /// The size of one that was saved without.
    const SIZE: [f32; 2] = [5.0; 2];

    /// One of `size` metres along the X and Z of its place. The scale there does not count.
    pub fn new(place: &Placement, [width, length]: [f32; 2]) -> Self {
        let [x, z] = place.position.metres();
        let [along_x, _, along_z] = place.axes;
        let corner = |east: f32, north: f32| {
            let (east, north) = (east * width, north * length);
            [
                x + f64::from(east * along_x[0] + north * along_z[0]),
                z + f64::from(east * along_x[2] + north * along_z[2]),
            ]
        };
        Self {
            corners: [
                corner(-0.5, -0.5),
                corner(0.5, -0.5),
                corner(0.5, 0.5),
                corner(-0.5, 0.5),
            ],
        }
    }

    fn find(entity: View) -> Result<Option<Self>, Error> {
        let mut parts = entity.objects("Component");
        let place = parts.find(|part| part.class() == "cPosOri");
        let Some((place, size)) = place.zip(saved_hole(entity)) else {
            return Ok(None);
        };
        Ok(Some(Self::new(&Placement::from_component(place)?, size)))
    }
}

/// The size of the hole that an object makes, if it makes one.
pub(crate) fn saved_hole(entity: View) -> Option<[f32; 2]> {
    let mut parts = entity.objects("Component");
    let hole = parts.find(|part| part.class() == "cTunnelComponent")?;
    // The game marks a size that was never set with the largest number there is.
    let side = |name| hole.find_f32(name).filter(|&side| side < f32::MAX);
    let size = side("Width").zip(side("Length"));
    Some(size.map_or(GroundHole::SIZE, |(width, length)| [width, length]))
}

/// The holes among the objects placed on one tile.
pub fn read_holes(bytes: &[u8]) -> Result<Vec<GroundHole>, Error> {
    // Most tiles have none, and the name is in a file as it is, so those need no parsing.
    const NAME: &[u8] = b"cTunnelComponent";
    if !bytes.windows(NAME.len()).any(|here| here == NAME) {
        return Ok(Vec::new());
    }
    let holes = read_records(bytes, GroundHole::find)?;
    Ok(holes.into_iter().flatten().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{entity, far_vector, floats, records};

    #[test]
    fn a_hole_is_a_rectangle_around_its_place() {
        let position = far_vector([1, -1], [10.0, 20.0]).replace("cFarVector2", "RFarPosition");
        // Turned by a quarter, so its width runs north and its length west. Its scale is not used.
        let place = format!(
            r#"<cPosOri>{}<RFarMatrix><cFarMatrix>{}{}{}<Height d:type="sFloat32">5</Height>
            <RFarPosition><cFarVector2>{}</cFarVector2></RFarPosition></cFarMatrix></RFarMatrix></cPosOri>"#,
            floats("Scale", &[3.0; 4]),
            floats("RXAxis", &[0.0, 0.0, 1.0, 0.0]),
            floats("RYAxis", &[0.0, 1.0, 0.0, 0.0]),
            floats("RZAxis", &[-1.0, 0.0, 0.0, 0.0]),
            position
                .trim_start_matches("<RFarPosition>")
                .trim_end_matches("</RFarPosition>"),
        );
        let size = |width: f32| {
            format!(
                r#"<cTunnelComponent><Width d:type="sFloat32">{width}</Width>
                <Length d:type="sFloat32">6</Length></cTunnelComponent>"#
            )
        };
        let read = |parts: String| read_holes(records(&entity(&parts)).as_bytes()).unwrap();
        let hole = GroundHole {
            corners: [
                [1037.0, -1014.0],
                [1037.0, -994.0],
                [1031.0, -994.0],
                [1031.0, -1014.0],
            ],
        };
        assert_eq!(read(size(20.0) + &place), [hole]);
        let unset = read(size(f32::MAX) + &place)[0].corners;
        assert_eq!([unset[0], unset[2]], [[1036.5, -1006.5], [1031.5, -1001.5]]);
        assert_eq!(read(place), []);
        assert_eq!(read_holes(b"").unwrap(), []);
    }
}
