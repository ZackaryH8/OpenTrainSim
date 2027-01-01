use std::path::{Path, PathBuf};

use crate::MapProjection;
use crate::types::BlueprintSet;
use crate::view::{View, read};
use crate::weather::is_true;
use crate::{
    BlueprintId, Curve, Entity, Error, GroundHole, GroundMix, Guid, LocalisedText, Network,
    Scenario, Terrain, read_curve_tile, read_ground_mix, read_holes, read_network, read_scenery,
    read_terrain,
};

/// What `RouteProperties.xml` says.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RouteProperties {
    pub id: Guid,
    pub name: LocalisedText,
    pub blueprint: Option<BlueprintId>,
    /// For spring, summer, autumn and winter.
    pub skies: [Option<BlueprintId>; 4],
    pub weather: Option<BlueprintId>,
    pub terrain: Option<BlueprintId>,
    pub map: Option<BlueprintId>,
    /// Latitude and longitude of the route's origin in degrees.
    pub origin: Option<[f32; 2]>,
    /// Where longitudes and latitudes are on the route.
    pub projection: Option<MapProjection>,
    /// Seconds its clocks are ahead of universal time, and how much more in summer, if it says so.
    pub time_zone: Option<[f32; 2]>,
    /// `HasSpeedsigns`: limits are told by the signs beside the track.
    pub speed_signs: bool,
    /// The products whose files the route uses.
    pub products: Vec<BlueprintSet>,
}

impl RouteProperties {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let root = root.expect("cRouteProperties")?;
            let skies = root.find("Skies");
            let sky = |field| BlueprintId::find(skies?, field);
            let projection = root.find("MapProjection");
            let projection = projection.and_then(|owner| owner.find("MapProjection"));
            let origin = projection
                .and_then(|projection| projection.find("Origin"))
                .and_then(|origin| Some([origin.find_f32("Lat")?, origin.find_f32("Long")?]));
            Ok(Self {
                id: Guid::read(root, "ID")?,
                name: LocalisedText::read(root, "DisplayName"),
                blueprint: BlueprintId::find(root, "BlueprintID"),
                skies: [
                    sky("SpringSkyBlueprint"),
                    sky("SummerSkyBlueprint"),
                    sky("AutumnSkyBlueprint"),
                    sky("WinterSkyBlueprint"),
                ],
                weather: BlueprintId::find(root, "WeatherBlueprint"),
                terrain: BlueprintId::find(root, "TerrainBlueprint"),
                map: BlueprintId::find(root, "MapBlueprint"),
                origin,
                projection: projection.and_then(|p| MapProjection::read(p).ok()),
                time_zone: is_true(root, "HasTimeZoneSet").then(|| {
                    ["TimeZone", "SummerTime"].map(|field| root.find_f32(field).unwrap_or_default())
                }),
                speed_signs: is_true(root, "HasSpeedsigns"),
                products: read_products(root),
            })
        })
    }
}

pub(crate) fn read_products(root: View) -> Vec<BlueprintSet> {
    root.objects("RBlueprintSetPreLoad")
        .filter_map(BlueprintSet::read)
        .collect()
}

/// The parts of a route that are stored one file per tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Terrain,
    GroundMix,
    Scenery,
    Track,
    Roads,
    Lofts,
}

impl Layer {
    pub const ALL: [Self; 6] = [
        Self::Terrain,
        Self::GroundMix,
        Self::Scenery,
        Self::Track,
        Self::Roads,
        Self::Lofts,
    ];

    fn folder(self) -> &'static str {
        match self {
            Self::Terrain => "Terrain",
            Self::GroundMix => "MixMap",
            Self::Scenery => "Scenery",
            Self::Track => "Networks/Track Tiles",
            Self::Roads => "Networks/Road Tiles",
            Self::Lofts => "Networks/Loft Tiles",
        }
    }
}

/// A route's folder. Everything but the properties is read when asked for.
#[derive(Debug, Clone)]
pub struct Route {
    folder: PathBuf,
    pub properties: RouteProperties,
}

impl Route {
    pub fn open(folder: impl Into<PathBuf>) -> Result<Self, Error> {
        let folder = folder.into();
        let properties = load(&folder, "RouteProperties", RouteProperties::read)?
            .ok_or_else(|| Error::NoFile("RouteProperties").in_file(&folder))?;
        Ok(Self { folder, properties })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The tiles of a layer, in order. Empty if the route does not have the layer.
    pub fn tiles(&self, layer: Layer) -> Result<Vec<[i32; 2]>, Error> {
        tiles_in(&self.folder.join(layer.folder()))
    }

    pub fn terrain(&self, tile: [i32; 2]) -> Result<Option<Terrain>, Error> {
        Ok(self
            .load_tile(Layer::Terrain, tile, read_terrain)?
            .flatten())
    }

    pub fn ground_mix(&self, tile: [i32; 2]) -> Result<Option<GroundMix>, Error> {
        Ok(self
            .load_tile(Layer::GroundMix, tile, read_ground_mix)?
            .flatten())
    }

    pub fn scenery(&self, tile: [i32; 2]) -> Result<Vec<Entity>, Error> {
        Ok(self
            .load_tile(Layer::Scenery, tile, read_scenery)?
            .unwrap_or_default())
    }

    /// The holes cut into the ground from this tile. They can reach onto others.
    pub fn holes(&self, tile: [i32; 2]) -> Result<Vec<GroundHole>, Error> {
        Ok(self
            .load_tile(Layer::Scenery, tile, read_holes)?
            .unwrap_or_default())
    }

    /// The objects the route keeps apart from its tiles, such as large stations and landmarks.
    pub fn global_scenery(&self) -> Result<Vec<Entity>, Error> {
        let folder = self.folder.join(Layer::Scenery.folder());
        Ok(load(&folder, "GlobalScenery", read_scenery)?.unwrap_or_default())
    }

    /// The whole track network, without its curves.
    pub fn track(&self) -> Result<Network, Error> {
        Ok(load(&self.folder.join("Networks"), "Tracks", read_network)?.unwrap_or_default())
    }

    /// The shape of the track whose curves are in this tile, by ribbon.
    pub fn track_curves(&self, tile: [i32; 2]) -> Result<Vec<(Guid, Vec<Curve>)>, Error> {
        Ok(self
            .load_tile(Layer::Track, tile, read_curve_tile)?
            .unwrap_or_default())
    }

    pub fn roads(&self, tile: [i32; 2]) -> Result<Network, Error> {
        Ok(self
            .load_tile(Layer::Roads, tile, read_network)?
            .unwrap_or_default())
    }

    pub fn lofts(&self, tile: [i32; 2]) -> Result<Network, Error> {
        Ok(self
            .load_tile(Layer::Lofts, tile, read_network)?
            .unwrap_or_default())
    }

    /// The folders of the route's scenarios, in order, to open with [`Scenario::open`].
    pub fn scenarios(&self) -> Result<Vec<PathBuf>, Error> {
        let folder = self.folder.join("Scenarios");
        let mut found: Vec<_> = entries(&folder)?
            .into_iter()
            .filter(|path| path.extension().is_none())
            .collect();
        found.sort();
        Ok(found)
    }

    fn load_tile<T>(
        &self,
        layer: Layer,
        tile: [i32; 2],
        parse: impl Fn(&[u8]) -> Result<T, Error>,
    ) -> Result<Option<T>, Error> {
        load(&self.folder.join(layer.folder()), &tile_name(tile), parse)
    }
}

impl Scenario {
    /// The extra objects this scenario places on a tile.
    pub fn scenery(&self, tile: [i32; 2]) -> Result<Vec<Entity>, Error> {
        Ok(self.load_scenery(tile, read_scenery)?.unwrap_or_default())
    }

    /// The same, read by `parse`. `None` if the scenario has nothing on the tile.
    pub(crate) fn load_scenery<T>(
        &self,
        tile: [i32; 2],
        parse: impl Fn(&[u8]) -> Result<T, Error>,
    ) -> Result<Option<T>, Error> {
        load(&self.folder.join("Scenery"), &tile_name(tile), parse)
    }

    pub fn scenery_tiles(&self) -> Result<Vec<[i32; 2]>, Error> {
        tiles_in(&self.folder.join("Scenery"))
    }
}

/// Parses a file given without its ending. `None` if there is none.
pub(crate) fn load<T>(
    folder: &Path,
    name: &str,
    parse: impl Fn(&[u8]) -> Result<T, Error>,
) -> Result<Option<T>, Error> {
    // The game does the same for `InitialSave`, the only file seen in both forms.
    for ending in ["bin", "xml"] {
        let path = folder.join(format!("{name}.{ending}"));
        match assets::read_file(&path) {
            Ok(bytes) => return parse(&bytes).map(Some).map_err(|e| e.in_file(&path)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(Error::from(error).in_file(&path)),
        }
    }
    Ok(None)
}

/// What is in a folder, loose or in an archive. Nothing if it does not exist.
fn entries(folder: &Path) -> Result<Vec<PathBuf>, Error> {
    assets::list_folder(folder).map_err(|error| Error::from(error).in_file(folder))
}

fn tiles_in(folder: &Path) -> Result<Vec<[i32; 2]>, Error> {
    let mut tiles: Vec<_> = entries(folder)?
        .iter()
        .filter(|path| {
            matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("bin" | "xml")
            )
        })
        .filter_map(|path| parse_tile_name(path.file_stem()?.to_str()?))
        .collect();
    tiles.sort_unstable();
    tiles.dedup();
    Ok(tiles)
}

/// A sign and six digits for X, then for Y: `-000063+000003`.
fn tile_name([x, y]: [i32; 2]) -> String {
    format!("{x:+07}{y:+07}")
}

fn parse_tile_name(name: &str) -> Option<[i32; 2]> {
    let tile = [name.get(..7)?.parse().ok()?, name.get(7..)?.parse().ok()?];
    // Anything else could not be opened by its tile.
    (tile_name(tile) == name).then_some(tile)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{entity, records};

    #[test]
    fn tile_names_round_trip() {
        assert_eq!(tile_name([-63, 3]), "-000063+000003");
        assert_eq!(parse_tile_name("-000063+000003"), Some([-63, 3]));
        assert_eq!(parse_tile_name("+000000+000000"), Some([0, 0]));
        for bad in [
            "",
            "-000063",
            "-000000+000000",
            "-63+3",
            "é00000+000000",
            "Tracks",
        ] {
            assert_eq!(parse_tile_name(bad), None, "{bad}");
        }
    }

    #[test]
    fn global_scenery_is_apart_from_the_tiles() {
        let folder = std::env::temp_dir().join(format!("ots-global-{}", std::process::id()));
        let scenery = folder.join("Scenery");
        std::fs::create_dir_all(&scenery).unwrap();
        let route = Route {
            folder: folder.clone(),
            properties: RouteProperties::default(),
        };
        let without = route.global_scenery();
        std::fs::write(scenery.join("GlobalScenery.xml"), records(&entity(""))).unwrap();
        let with = route.global_scenery();
        let tiles = route.tiles(Layer::Scenery);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(without.unwrap(), []);
        assert_eq!(with.unwrap()[0].name, "Thing");
        assert_eq!(tiles.unwrap(), Vec::<[i32; 2]>::new());
    }

    #[test]
    fn route_properties() {
        let blueprint = |path: &str| {
            format!(
                "<a><BlueprintSetID><b><Provider>P</Provider><Product>Q</Product></b>\
                 </BlueprintSetID><BlueprintID>{path}</BlueprintID></a>"
            )
        };
        let xml = format!(
            r#"<cRouteProperties xmlns:d="http://www.kuju.com/TnT/2003/Delta">
            <ID><cGUID><UUID><e d:type="sUInt64">1</e><e d:type="sUInt64">2</e></UUID></cGUID></ID>
            <DisplayName><t><English>Line</English><French></French><Key>k</Key></t></DisplayName>
            <Skies><s><SummerSkyBlueprint>{}</SummerSkyBlueprint></s></Skies>
            <WeatherBlueprint>{}</WeatherBlueprint>
            <MapProjection><o><MapProjection><u><Origin><g>
                <Lat d:type="sFloat64">53.5</Lat><Long d:type="sFloat64">-2.25</Long>
            </g></Origin><MapOffset><c><Easting d:type="sFloat64">195315.5</Easting>
                <Northing d:type="sFloat64">5711210.25</Northing></c></MapOffset>
            <ZoneNumber d:type="sInt32">30</ZoneNumber></u></MapProjection></o></MapProjection>
            <HasSpeedsigns d:type="bool">1</HasSpeedsigns>
            <RBlueprintSetPreLoad><s><Provider>P</Provider><Product>Q</Product></s>
            </RBlueprintSetPreLoad></cRouteProperties>"#,
            blueprint("summer.xml"),
            blueprint(""),
        );
        let route = RouteProperties::read(xml.as_bytes()).unwrap();
        assert_eq!(route.id, Guid([1, 2]));
        assert_eq!(route.name.any(), "Line");
        assert_eq!(route.name.texts.len(), 1);
        assert_eq!(route.skies[1].as_ref().unwrap().path, "summer.xml");
        assert_eq!(route.skies[0], None);
        assert_eq!(route.weather, None);
        assert!(route.speed_signs);
        assert_eq!(route.origin, Some([53.5, -2.25]));
        let projection = route.projection.unwrap();
        assert_eq!(projection.zone, 30);
        assert_eq!(projection.offset, [195_315.5, 5_711_210.25]);
        assert_eq!(route.products[0].product, "Q");
        assert!(matches!(
            RouteProperties::read(b"<Other/>"),
            Err(Error::WrongRoot(_))
        ));
    }
}
