use std::fmt;

use crate::Error;
use crate::Planting;
use crate::hole::saved_hole;
use crate::shelter::Darkness;
use crate::view::View;
use crate::water::{Water, saved_water};

/// The side of a tile in metres.
pub const TILE_SIZE: f32 = 1024.0;

/// The tile that positions given to scripts, and the noise of the track's unevenness, are measured
/// from: the camera's, or one it has just left (specs: `lua-api/getNearPosition.md`, `consist.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NearOrigin([i32; 2]);

impl NearOrigin {
    /// The camera is at this X and Z, metres. The corner measured from is kept until the camera
    /// is nearer to the one of the tile it is in (IDA `cGraphicsEngine::sub_18090A690`).
    pub fn follow(&mut self, camera: [f64; 2]) {
        let here = Self(camera.map(|metres| (metres / f64::from(TILE_SIZE)).floor() as i32));
        let from = |corner: Self| {
            let [x, z] = corner.metres();
            (camera[0] - x).powi(2) + (camera[1] - z).powi(2)
        };
        if from(*self) > from(here) {
            *self = here;
        }
    }

    /// X and Z, metres from the route's origin.
    pub fn metres(self) -> [f64; 2] {
        self.0.map(|tile| f64::from(tile) * f64::from(TILE_SIZE))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Guid(pub [u64; 2]);

impl Guid {
    pub(crate) fn find(view: View, field: &str) -> Option<Self> {
        let parts = view.find(field)?.u64_list("UUID");
        Some(Self(parts.try_into().ok()?))
    }

    pub(crate) fn read(view: View, field: &'static str) -> Result<Self, Error> {
        Self::find(view, field).ok_or_else(|| view.missing(field))
    }

    pub fn is_null(self) -> bool {
        self == Self::default()
    }
}

impl fmt::Display for Guid {
    /// The usual text form, as in folder names.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [first, second] = self.0;
        let second = second.swap_bytes();
        write!(
            f,
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            first as u32,
            (first >> 32) as u16,
            (first >> 48) as u16,
            second >> 48,
            second & 0xffff_ffff_ffff
        )
    }
}

/// All files of one product: `Assets/<provider>/<product>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BlueprintSet {
    pub provider: String,
    pub product: String,
}

impl BlueprintSet {
    pub(crate) fn read(set: View) -> Option<Self> {
        Some(Self {
            provider: set.find_text("Provider")?.to_owned(),
            product: set.find_text("Product")?.to_owned(),
        })
    }
}

/// Names a blueprint file: `Assets/<provider>/<product>/<path>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct BlueprintId {
    pub provider: String,
    pub product: String,
    /// As written in the file, with `\` between folders and the ending `.xml`, though the
    /// file itself is usually `.bin`. Letter case varies.
    pub path: String,
}

impl BlueprintId {
    /// `None` if the field is absent or names nothing.
    pub(crate) fn find(view: View, field: &str) -> Option<Self> {
        Self::read(view.find(field)?)
    }

    /// The ID `id` holds, `None` if it names nothing.
    pub(crate) fn read(id: View) -> Option<Self> {
        let set = id.find("BlueprintSetID")?;
        let path = id
            .find_text("BlueprintID")
            .filter(|path| !path.is_empty())?;
        Some(Self {
            provider: set.find_text("Provider")?.to_owned(),
            product: set.find_text("Product")?.to_owned(),
            path: path.to_owned(),
        })
    }
}

/// A place on the map, exact however far it is from the route's origin.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Position {
    /// X and Z in whole tiles.
    pub tile: [i32; 2],
    /// X and Z in metres from the tile's south-west corner.
    pub offset: [f32; 2],
}

impl Position {
    pub(crate) fn read(view: View, field: &'static str) -> Result<Self, Error> {
        Self::from_vector(view.object(field)?)
    }

    fn from_vector(vector: View) -> Result<Self, Error> {
        let axis = |name| {
            let axis = vector.object(name)?;
            Ok::<_, Error>((
                axis.object("RouteCoordinate")?.i32("Distance")?,
                axis.object("TileCoordinate")?.f32("Distance")?,
            ))
        };
        let ((tile_x, x), (tile_z, z)) = (axis("X")?, axis("Z")?);
        Ok(Self {
            tile: [tile_x, tile_z],
            offset: [x, z],
        })
    }

    /// X and Z in metres from the route's origin.
    pub fn metres(self) -> [f64; 2] {
        let axis =
            |i: usize| f64::from(self.tile[i]) * f64::from(TILE_SIZE) + f64::from(self.offset[i]);
        [axis(0), axis(1)]
    }
}

/// Where something stands, and which way it is turned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub position: Position,
    pub height: f32,
    /// The directions of the object's own X, Y and Z in the world.
    pub axes: [[f32; 3]; 3],
    pub scale: [f32; 3],
}

impl Placement {
    pub(crate) fn from_component(component: View) -> Result<Self, Error> {
        let scale = component.find_floats::<4>("Scale");
        Ok(Self {
            scale: scale.map_or([1.0; 3], |[x, y, z, _]| [x, y, z]),
            ..Self::from_matrix(component.object("RFarMatrix")?)?
        })
    }

    /// From a `cFarMatrix`.
    pub(crate) fn from_matrix(matrix: View) -> Result<Self, Error> {
        let axis = |name| matrix.floats::<4>(name).map(|[x, y, z, _]| [x, y, z]);
        Ok(Self {
            position: Position::read(matrix, "RFarPosition")?,
            height: matrix.f32("Height")?,
            axes: [axis("RXAxis")?, axis("RYAxis")?, axis("RZAxis")?],
            scale: [1.0; 3],
        })
    }
}

/// An object made from a blueprint.
#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    /// Null in older files.
    pub id: Guid,
    pub name: String,
    /// A few decals have none.
    pub blueprint: Option<BlueprintId>,
    /// Replaces the textures of `blueprint`.
    pub reskin: Option<BlueprintId>,
    pub placement: Option<Placement>,
    /// The route's own adjustment of each of the blueprint's children, in their order, in the
    /// child's frame (`StaticChildrenMatrix`). Stored by column, as the blueprint's are. Empty
    /// where the route moved nothing.
    pub child_matrices: Vec<[f32; 16]>,
    /// What the route saved for the object's own light, which replaces its blueprint's.
    pub saved_light: Option<SavedLight>,
    /// What grows on the area it outlines, if it is an asset block.
    pub planting: Option<Box<Planting>>,
    /// Metres across, up and along of a collision or occlusion volume, where the route saved its own
    /// in place of the blueprint's.
    pub volume: Option<[f32; 3]>,
    /// How dark an occlusion volume is, where the route saved its own values.
    pub darkness: Option<Darkness>,
    /// Metres across and along of a tunnel's opening in the ground (`cTunnelComponent`).
    pub tunnel: Option<[f32; 2]>,
    /// Which rows of its three palettes the object's own model has its colours from.
    pub palettes: Option<[u8; 3]>,
    /// Set if it is a stretch of water; empty inside if the route saved no size for it.
    pub water: Option<Option<Water>>,
}

/// The adjustments of an object's children, or nothing if none of them does anything.
fn child_matrices(view: View) -> Vec<[f32; 16]> {
    const IDENTITY: [f32; 16] = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let matrices: Vec<[f32; 16]> = view
        .objects("Component")
        .find(|component| component.class() == "cEntityContainer")
        .map(|container| container.float_arrays("StaticChildrenMatrix"))
        .unwrap_or_default();
    let same = |matrix: &[f32; 16]| {
        matrix
            .iter()
            .zip(IDENTITY)
            .all(|(a, b)| (a - b).abs() < 1e-5)
    };
    if matrices.iter().all(same) {
        Vec::new()
    } else {
        matrices
    }
}

impl Entity {
    pub(crate) fn read(view: View) -> Result<Self, Error> {
        Ok(Self {
            id: Guid::find(view, "EntityID").unwrap_or_default(),
            name: view.text("Name")?.to_owned(),
            blueprint: BlueprintId::find(view, "BlueprintID"),
            reskin: BlueprintId::find(view, "ReskinBlueprintID"),
            placement: view
                .objects("Component")
                .find(|component| component.class() == "cPosOri")
                .map(Placement::from_component)
                .transpose()?,
            child_matrices: child_matrices(view),
            saved_light: SavedLight::find(view),
            planting: Planting::find(view).map(Box::new),
            volume: saved_volume(view),
            darkness: Darkness::saved(view),
            tunnel: saved_hole(view),
            palettes: view.objects("Component").find_map(saved_palettes),
            water: saved_water(view),
        })
    }
}

/// The values a placed light keeps for itself in place of its blueprint's
/// (`cPointLightComponent` or `cSpotLightComponent` with `Saved` set; spec: `lights.md`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SavedLight {
    pub radius: Option<f32>,
    /// Red, green and blue.
    pub colour: Option<[f32; 3]>,
    /// The half-angles in degrees of a spot light's cone: none beyond `phi`, full within `theta`.
    pub phi: Option<f32>,
    pub theta: Option<f32>,
}

impl SavedLight {
    fn find(view: View) -> Option<Self> {
        let light = view.objects("Component").find(|component| {
            matches!(
                component.class(),
                "cPointLightComponent" | "cSpotLightComponent"
            )
        })?;
        if !light.flag("Saved") {
            return None;
        }
        let colour = light.find("Colour").and_then(|colour| {
            let colour = colour.direct_objects().next().unwrap_or(colour);
            Some([
                colour.find_f32("Red")?,
                colour.find_f32("Green")?,
                colour.find_f32("Blue")?,
            ])
        });
        Some(Self {
            radius: light.find_f32("Radius"),
            colour,
            phi: light.find_f32("Phi"),
            theta: light.find_f32("Theta"),
        })
    }
}

fn saved_volume(view: View) -> Option<[f32; 3]> {
    let part = |class: &str| {
        let mut parts = view.objects("Component");
        parts.find(|component| component.class() == class)
    };
    let volume = part("cCollisionVolumeComponent").or_else(|| part("cVolume"))?;
    volume.flag("Saved").then(|| volume_size(volume))
}

/// The palette rows a render component keeps for itself.
fn saved_palettes(component: View) -> Option<[u8; 3]> {
    let row = |field| u8::try_from(component.find_i32(field)?).ok();
    Some([
        row("Palette0Index")?,
        row("Palette1Index")?,
        row("Palette2Index")?,
    ])
}

/// The size a volume or its blueprint gives, 0 for what it leaves out.
pub(crate) fn volume_size(view: View) -> [f32; 3] {
    ["Width", "Height", "Length"].map(|side| view.find_f32(side).unwrap_or_default())
}

/// Along a ribbon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Direction {
    Forwards,
    Backwards,
    #[default]
    Either,
}

impl Direction {
    pub(crate) fn read(view: View, field: &'static str) -> Result<Self, Error> {
        match view.object(field)?.text("_dir")? {
            "forwards" => Ok(Self::Forwards),
            "backwards" => Ok(Self::Backwards),
            "either" => Ok(Self::Either),
            other => Err(Error::Unknown {
                field: "direction",
                value: other.to_owned(),
            }),
        }
    }
}

/// Text in several languages.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LocalisedText {
    /// Looks the text up in `.lan` files.
    pub key: String,
    /// Language and text, without the empty ones. Languages are named as in the files:
    /// `English`, `French`, or a code such as `da`.
    pub texts: Vec<(String, String)>,
}

impl LocalisedText {
    /// Absent text is empty.
    pub(crate) fn read(view: View, field: &str) -> Self {
        let Some(text) = view.find(field) else {
            return Self::default();
        };
        let more = text
            .objects("Other")
            .filter_map(|pair| Some((pair.find_text("Language")?, pair.find_text("String")?)));
        Self {
            key: text.find_text("Key").unwrap_or_default().to_owned(),
            texts: text
                .all_text()
                .filter(|&(language, _)| language != "Key")
                .chain(more)
                .filter(|(_, text)| !text.is_empty())
                .map(|(language, text)| (language.to_owned(), text.to_owned()))
                .collect(),
        }
    }

    pub fn in_language(&self, language: &str) -> Option<&str> {
        self.texts
            .iter()
            .find(|(name, _)| name == language)
            .map(|(_, text)| text.as_str())
    }

    /// The English text, or else the first there is in the game's order (0x1806edb50).
    pub fn any(&self) -> &str {
        const ORDER: [&str; 8] = [
            "English", "German", "Spanish", "Polish", "Russian", "French", "Italian", "Dutch",
        ];
        (ORDER.iter())
            .find_map(|language| self.in_language(language))
            .or(self.texts.first().map(|(_, text)| text.as_str()))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guids_have_the_text_form_of_the_files() {
        let guid = Guid([0x7788_5566_1122_3344, 0x00ff_eedd_ccbb_aa99]);
        assert_eq!(guid.to_string(), "11223344-5566-7788-99aa-bbccddeeff00");
        assert!(Guid::default().is_null());
    }

    #[test]
    fn a_placed_object_may_move_its_children() {
        let matrices = |x: f32| {
            format!(
                r#"<cEntityContainer><StaticChildrenMatrix>
                <e d:numElements="16" d:elementType="sFloat32">1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1</e>
                <e d:numElements="16" d:elementType="sFloat32">1 0 0 0 0 1 0 0 0 0 1 0 {x} 0 0 1</e>
                </StaticChildrenMatrix></cEntityContainer>"#
            )
        };
        let read = |components: &str| {
            let xml = crate::testing::records(&crate::testing::entity(components));
            let mut entities = crate::view::read_records(xml.as_bytes(), Entity::read).unwrap();
            entities.remove(0).child_matrices
        };
        let moved = read(&matrices(2.5));
        assert_eq!((moved.len(), moved[1][12]), (2, 2.5));
        assert!(read(&matrices(0.0)).is_empty());
    }

    #[test]
    fn a_placed_object_keeps_its_palettes() {
        let read = |components: &str| {
            let xml = crate::testing::records(&crate::testing::entity(components));
            let mut entities = crate::view::read_records(xml.as_bytes(), Entity::read).unwrap();
            entities.remove(0).palettes
        };
        let saved = r#"<cAnimSceneryRender><Palette0Index d:type="sUInt8">57</Palette0Index>
            <Palette1Index d:type="sUInt8">8</Palette1Index>
            <Palette2Index d:type="sUInt8">195</Palette2Index></cAnimSceneryRender>"#;
        assert_eq!(read(saved), Some([57, 8, 195]));
        assert_eq!(read("<cAnimSceneryRender></cAnimSceneryRender>"), None);
    }

    #[test]
    fn a_saved_light_keeps_its_own_values() {
        let read = |saved: u8| {
            let light = format!(
                r#"<cPointLightComponent><Radius d:type="sFloat32">100</Radius><Colour><cHcColour>
                <Red d:type="sFloat32">0.5</Red><Green d:type="sFloat32">0.25</Green>
                <Blue d:type="sFloat32">0.125</Blue></cHcColour></Colour><Saved d:type="bool">{saved}</Saved></cPointLightComponent>"#
            );
            let xml = crate::testing::records(&crate::testing::entity(&light));
            let mut entities = crate::view::read_records(xml.as_bytes(), Entity::read).unwrap();
            entities.remove(0).saved_light
        };
        let saved = read(1).unwrap();
        assert_eq!(saved.radius, Some(100.0));
        assert_eq!(saved.colour, Some([0.5, 0.25, 0.125]));
        assert_eq!(saved.phi, None);
        assert_eq!(read(0), None);
    }

    #[test]
    fn a_placed_volume_keeps_its_own_size() {
        let read = |saved: u8| {
            let volume = format!(
                r#"<cCollisionVolumeComponent><Saved d:type="bool">{saved}</Saved>
                <Width d:type="sFloat32">1</Width><Height d:type="sFloat32">5</Height>
                <Length d:type="sFloat32">1.5</Length></cCollisionVolumeComponent>"#
            );
            let xml = crate::testing::records(&crate::testing::entity(&volume));
            let mut entities = crate::view::read_records(xml.as_bytes(), Entity::read).unwrap();
            entities.remove(0).volume
        };
        assert_eq!(read(1), Some([1.0, 5.0, 1.5]));
        assert_eq!(read(0), None);
    }

    #[test]
    fn positions_count_tiles_from_the_south_west() {
        let position = Position {
            tile: [-1, 2],
            offset: [1000.0, 0.5],
        };
        assert_eq!(position.metres(), [-24.0, 2048.5]);
    }
}
