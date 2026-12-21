use crate::view::{View, read_records};
use crate::{Entity, Error};

/// The shape of the ground on one tile.
#[derive(Debug, Clone, PartialEq)]
pub struct Terrain {
    heights: Vec<f32>,
}

impl Terrain {
    /// Samples along each side of a tile.
    pub const SIZE: usize = 128;
    /// Metres between samples. The sample after the last one is the first of the next tile.
    pub const SPACING: f32 = 8.0;

    #[cfg(test)]
    pub(crate) fn from_heights(height: impl Fn(usize, usize) -> f32) -> Self {
        let samples = (0..CELLS).map(|index| height(index % Self::SIZE, index / Self::SIZE));
        Self {
            heights: samples.collect(),
        }
    }

    /// Height in metres, counted from the south-west corner.
    ///
    /// # Panics
    /// If `east` or `north` is not below [`SIZE`](Self::SIZE).
    pub fn height(&self, east: usize, north: usize) -> f32 {
        assert!(east < Self::SIZE && north < Self::SIZE);
        self.heights[north * Self::SIZE + east]
    }
}

/// The ground textures painted on one tile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroundMix {
    points: Vec<[GroundLayer; 3]>,
}

impl GroundMix {
    /// What is painted at a sample of the [`Terrain`].
    ///
    /// # Panics
    /// If `east` or `north` is not below [`Terrain::SIZE`].
    pub fn at(&self, east: usize, north: usize) -> [GroundLayer; 3] {
        assert!(east < Terrain::SIZE && north < Terrain::SIZE);
        self.points[north * Terrain::SIZE + east]
    }
}

/// How strongly a ground texture shows at a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GroundLayer {
    /// Its number in the route's palette, counted from 1. 0 is no texture.
    pub texture: u16,
    /// -64 to 63.
    pub strength: i8,
}

impl GroundLayer {
    fn unpack(bytes: [u8; 2]) -> Self {
        let packed = u16::from_le_bytes(bytes);
        Self {
            texture: packed & 0x3ff,
            strength: ((packed.cast_signed() >> 10) * 2) as i8,
        }
    }
}

const CELLS: usize = Terrain::SIZE * Terrain::SIZE;

/// `None` if the file has no records.
pub fn read_terrain(bytes: &[u8]) -> Result<Option<Terrain>, Error> {
    let tiles = read_records(bytes, |tile| {
        let heights = tile.expect("cHeightFieldTile")?.blob(CELLS * 4)?;
        let (heights, _) = heights.as_chunks::<4>();
        Ok(Terrain {
            heights: heights.iter().copied().map(f32::from_le_bytes).collect(),
        })
    })?;
    Ok(tiles.into_iter().next())
}

/// `None` if the file has no records.
pub fn read_ground_mix(bytes: &[u8]) -> Result<Option<GroundMix>, Error> {
    let tiles = read_records(bytes, |tile| {
        let cells = tile.expect("cMixMap")?.blob(CELLS * 6)?;
        Ok(GroundMix {
            points: cells
                .as_chunks::<6>()
                .0
                .iter()
                .map(|&[a, b, c, d, e, f]| [[a, b], [c, d], [e, f]].map(GroundLayer::unpack))
                .collect(),
        })
    })?;
    Ok(tiles.into_iter().next())
}

/// The objects placed on one tile.
pub fn read_scenery(bytes: &[u8]) -> Result<Vec<Entity>, Error> {
    read_records(bytes, |object: View| Entity::read(object))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{entity, far_vector, floats, records};

    fn blob(class: &str, bytes: &[u8]) -> String {
        let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        records(&format!(
            r#"<{class}><d:blob d:size="{}">{hex}</d:blob></{class}>"#,
            bytes.len()
        ))
    }

    #[test]
    fn heights_run_east_then_north() {
        let mut bytes = vec![0; CELLS * 4];
        bytes[(2 * 128 + 3) * 4..][..4].copy_from_slice(&12.5f32.to_le_bytes());
        let terrain = read_terrain(blob("cHeightFieldTile", &bytes).as_bytes())
            .unwrap()
            .unwrap();
        assert_eq!(terrain.height(3, 2), 12.5);
        assert_eq!(terrain.height(2, 3), 0.0);
    }

    #[test]
    fn painted_textures_are_packed_in_words() {
        let mut bytes = vec![0; CELLS * 6];
        // 124 is the strongest, 132 nearly the weakest.
        bytes[(128 + 2) * 6..][..6].copy_from_slice(&[47, 124, 14, 132, 1, 1]);
        let mix = read_ground_mix(blob("cMixMap", &bytes).as_bytes())
            .unwrap()
            .unwrap();
        let layer = |texture, strength| GroundLayer { texture, strength };
        assert_eq!(mix.at(2, 1), [layer(47, 62), layer(14, -62), layer(257, 0)]);
        assert_eq!(mix.at(1, 2), [GroundLayer::default(); 3]);
    }

    #[test]
    fn wrong_tiles_are_errors() {
        assert!(matches!(
            read_terrain(blob("cHeightFieldTile", &[0; 8]).as_bytes()),
            Err(Error::WrongSize { found: 8, .. })
        ));
        assert!(matches!(
            read_ground_mix(blob("cHeightFieldTile", &[0; 8]).as_bytes()),
            Err(Error::WrongRoot(_))
        ));
        assert_eq!(read_terrain(b"").unwrap(), None);
        assert!(matches!(read_terrain(b"\xff\xff"), Err(Error::NotUtf8)));
    }

    #[test]
    fn scenery_objects() {
        let placement = format!(
            r#"<cPosOri>{}<RFarMatrix><cFarMatrix><Height d:type="sFloat32">7</Height>{}{}{}
            <RFarPosition>{}</RFarPosition></cFarMatrix></RFarMatrix></cPosOri>"#,
            floats("Scale", &[1.0, 2.0, 1.0, 0.0]),
            floats("RXAxis", &[0.0, 0.0, 1.0, 0.0]),
            floats("RYAxis", &[0.0, 1.0, 0.0, 0.0]),
            floats("RZAxis", &[-1.0, 0.0, 0.0, 0.0]),
            far_vector([-5, 0], [655.5, 794.25]),
        );
        let xml = records(&format!("{}{}", entity(&placement), entity("")));
        let objects = read_scenery(xml.as_bytes()).unwrap();
        assert_eq!(objects[0].name, "Thing");
        assert_eq!(objects[0].blueprint.as_ref().unwrap().path, r"a\b.xml");
        assert_eq!(objects[0].reskin, None);
        let placement = objects[0].placement.unwrap();
        assert_eq!(placement.position.tile, [-5, 0]);
        assert_eq!(placement.height, 7.0);
        assert_eq!(placement.axes[2], [-1.0, 0.0, 0.0]);
        assert_eq!(placement.scale, [1.0, 2.0, 1.0]);
        assert_eq!(objects[1].placement, None);
    }

    #[test]
    fn older_objects_have_less() {
        let xml = records("<cDynamicEntity><Name>Patch</Name></cDynamicEntity>");
        let objects = read_scenery(xml.as_bytes()).unwrap();
        assert!(objects[0].id.is_null());
        assert_eq!(objects[0].blueprint, None);
    }
}
