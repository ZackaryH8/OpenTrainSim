use std::fmt;

use crate::Error;
use crate::view::View;

/// The side of a tile in metres.
pub const TILE_SIZE: f32 = 1024.0;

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
        let id = view.find(field)?;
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
    fn from_component(component: View) -> Result<Self, Error> {
        let matrix = component.object("RFarMatrix")?;
        let axis = |name| matrix.floats::<4>(name).map(|[x, y, z, _]| [x, y, z]);
        Ok(Self {
            position: Position::read(matrix, "RFarPosition")?,
            height: matrix.f32("Height")?,
            axes: [axis("RXAxis")?, axis("RYAxis")?, axis("RZAxis")?],
            scale: component
                .find_floats::<4>("Scale")
                .map_or([1.0; 3], |[x, y, z, _]| [x, y, z]),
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
        })
    }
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

    /// The English text, or else any.
    pub fn any(&self) -> &str {
        self.in_language("English")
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
    fn positions_count_tiles_from_the_south_west() {
        let position = Position {
            tile: [-1, 2],
            offset: [1000.0, 0.5],
        };
        assert_eq!(position.metres(), [-24.0, 2048.5]);
    }
}
