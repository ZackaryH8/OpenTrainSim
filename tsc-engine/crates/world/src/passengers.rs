//! What blueprints and routes say about the people on platforms (spec: `passengers.md`).

use crate::types::volume_size;
use crate::view::{View, read};
use crate::{BlueprintId, Error};

/// Where people come onto a platform, wait and leave, from its section blueprint.
#[derive(Debug, Clone, PartialEq)]
pub struct PlatformPeople {
    /// The [`PlatformCharacters`] that use it.
    pub characters: BlueprintId,
    pub entrances: PointRow,
    pub waiting: PointRow,
    pub exits: PointRow,
    /// Seconds a train loads here. 0 for the game's own 30.
    pub loading_time: f32,
    /// Metres across at a scale of 1.
    pub width: f32,
    /// Metres its top is above the ground (`EditorGroundOffset`).
    pub height: f32,
}

/// Points in a row along a platform.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PointRow {
    /// Metres from one to the next. 0 for a single one at the start.
    pub spacing: f32,
    /// Metres to the right of the platform's line.
    pub offset: f32,
}

impl PlatformPeople {
    /// `None` for a section that names no characters.
    pub(crate) fn read(section: View) -> Option<Self> {
        /// Metres across where the section does not say.
        const WIDTH: f32 = 4.0;
        let row = |name: &str| PointRow {
            spacing: number(section, &format!("{name}PointSpacing")),
            offset: number(section, &format!("{name}PointOffset")),
        };
        let width = section
            .find("Render")
            .and_then(|render| render.find_f32("CrossSectionWidth"));
        Some(Self {
            characters: BlueprintId::find(section, "PlatformCharacter")
                .filter(|id| !id.path.is_empty())?,
            entrances: row("Entrance"),
            waiting: row("Waiting"),
            exits: row("Exit"),
            loading_time: number(section, "LoadingTimeSeconds"),
            height: number(section, "EditorGroundOffset"),
            width: width.filter(|width| *width > 0.1).unwrap_or(WIDTH),
        })
    }
}

fn number(view: View, field: &str) -> f32 {
    let number = view.find_f32(field).unwrap_or_default();
    if number.is_finite() { number } else { 0.0 }
}

/// The people a kind of platform has, and how many (`cPlatformCharactersBlueprint`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlatformCharacters {
    pub characters: Vec<PlatformCharacter>,
    pub density: Vec<DensityBand>,
    /// The sound control of the crowd (`AudioControl`), in the form of a `ProxyName`. Empty for
    /// none.
    pub sound: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlatformCharacter {
    pub blueprint: BlueprintId,
    /// How often it is chosen, against the others.
    pub share: f32,
    /// Metres per second.
    pub walk_speed: f32,
    pub shuffle_speed: f32,
    /// Spring, summer, autumn and winter.
    pub seasons: [bool; 4],
    pub in_dry: bool,
    pub in_rain: bool,
}

/// How full platforms are from a time of day until the next one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DensityBand {
    /// Seconds since midnight.
    pub from: f32,
    /// People for every 100 m.
    pub percent: f32,
}

impl PlatformCharacters {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let list = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            Ok(Self {
                characters: list
                    .objects("PlatformCharacters")
                    .filter_map(PlatformCharacter::read)
                    .collect(),
                density: bands(list),
                sound: list
                    .find_text("AudioControl")
                    .unwrap_or_default()
                    .to_owned(),
            })
        })
    }
}

impl PlatformCharacter {
    fn read(view: View) -> Option<Self> {
        // Older files do not say, and mean always.
        let used = |field: &str| match (view.find_text(field), view.find_i32(field)) {
            (Some(text), _) => text != "eFalse",
            (_, Some(number)) => number != 0,
            _ => !view.has(field) || view.flag(field),
        };
        Some(Self {
            blueprint: BlueprintId::find(view, "PlatformCharacter")
                .filter(|id| !id.path.is_empty())?,
            share: number(view, "PercentageUsage"),
            walk_speed: number(view, "WalkGroundSpeed"),
            shuffle_speed: number(view, "ShuffleGroundSpeed"),
            seasons: ["Spring", "Summer", "Autumn", "Winter"]
                .map(|season| used(&format!("UseIn{season}"))),
            in_dry: used("UseInDry"),
            in_rain: used("UseInRain"),
        })
    }
}

fn bands(view: View) -> Vec<DensityBand> {
    let bands = view.objects("PopulationDensity").filter_map(|band| {
        let start = band.find("TimebandStart")?;
        let part = |names: [&str; 2]| {
            let mut found = names.iter().filter_map(|name| start.find_i32(name));
            found.next().unwrap_or_default()
        };
        let [hour, minute, second] = [
            part(["Hours", "_iHour"]),
            part(["Minutes", "_iMinute"]),
            part(["Seconds", "_iSeconds"]),
        ];
        Some(DensityBand {
            from: hour as f32 * 3600.0 + minute as f32 * 60.0 + second as f32,
            percent: number(band, "DensityPercentage"),
        })
    });
    bands.collect()
}

/// What a route says about one of its platforms (`cPlatformDescriptorProperty`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlatformDescriptor {
    /// In place of those of the characters.
    pub density: Vec<DensityBand>,
    /// The platform's edges, in pairs of one on each side: metres east and north of its start.
    pub edges: Vec<[f32; 2]>,
}

impl PlatformDescriptor {
    pub(crate) fn read(property: View) -> Self {
        let edges = property.float_arrays::<4>("EdgeContainer").into_iter();
        Self {
            density: bands(property),
            edges: edges.map(|[x, _, z, _]| [x, z]).collect(),
        }
    }
}

/// What people use a gate on a platform for (`GateDirection`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Entry,
    Exit,
    Both,
    /// Somewhere to wait, such as a shelter or a shop.
    Interest,
}

impl Gate {
    /// Reads a gate's blueprint. `None` if it is something else.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let gate = read(bytes, |root| {
            let object = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let component = object.find("PlatformGateComponentBP");
            let direction = component.and_then(|part| part.find_text("GateDirection"));
            Ok(match direction {
                Some("eGateEntry") => Some(Self::Entry),
                Some("eGateExit") => Some(Self::Exit),
                Some("eGateBoth") => Some(Self::Both),
                Some("eGateInterestPoint") => Some(Self::Interest),
                _ => None,
            })
        });
        gate.ok().flatten()
    }
}

/// A door that passengers use (`cPassengerDoorwayDef`), in the vehicle's space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Doorway {
    /// On the vehicle's right.
    pub right: bool,
    /// Metres to the right of the vehicle's middle, and ahead of it.
    pub at: [f32; 2],
}

impl Doorway {
    /// Those of the vehicle in this blueprint file.
    pub fn read_all(bytes: &[u8]) -> Result<Vec<Self>, Error> {
        read(bytes, |root| {
            let vehicle = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let component = vehicle.find("CargoComponent");
            let defs = component.map(|component| component.objects("CargoDef"));
            let doors = defs.into_iter().flatten();
            let doors = doors.filter(|def| def.class() == "cPassengerDoorwayDef");
            Ok(doors
                .map(|def| Self {
                    right: def.find_text("DoorSide") == Some("RHS"),
                    at: [number(def, "OffsetX"), number(def, "OffsetZ")],
                })
                .collect())
        })
    }
}

/// A box that a scenery object is solid in (`cCollisionComponentBlueprint`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionBox {
    /// Metres along its own X, Y and Z.
    pub size: [f32; 3],
    /// From the box to the object, by column.
    pub matrix: [f32; 16],
}

/// What people cannot walk through of a kind of scenery object.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Solid {
    pub boxes: Vec<CollisionBox>,
    /// It is a collision volume (`cCollisionVolumeBlueprint`), which nobody sees, and this many
    /// metres across, up and along unless the route says otherwise.
    pub volume: Option<[f32; 3]>,
}

impl Solid {
    /// That of the object in this blueprint file.
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let object = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let parts = || object.direct_objects().flat_map(View::direct_objects);
            let boxes = parts()
                .filter(|part| part.class() == "cCollisionComponentBlueprint")
                .flat_map(|part| part.objects("Boxes"));
            let boxes = boxes.filter_map(|one| {
                Some(CollisionBox {
                    size: ["Width", "Height", "Depth"].map(|side| number(one, side)),
                    matrix: one.float_list("Element").try_into().ok()?,
                })
            });
            let volume = parts().find(|part| part.class() == "cCollisionVolumeComponentBlueprint");
            Ok(Self {
                boxes: boxes.collect(),
                volume: volume.map(volume_size),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SectionBlueprint;

    fn blueprint(class: &str, parts: &str) -> Vec<u8> {
        format!(
            r#"<cBlueprintLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta"><Blueprint>
            <{class}>{parts}</{class}></Blueprint></cBlueprintLoader>"#
        )
        .into_bytes()
    }

    fn float(name: &str, value: f32) -> String {
        format!(r#"<{name} d:type="sFloat32">{value}</{name}>"#)
    }

    fn text(name: &str, value: &str) -> String {
        format!(r#"<{name} d:type="cDeltaString">{value}</{name}>"#)
    }

    fn id(name: &str, path: &str) -> String {
        format!(
            "<{name}><iBlueprintLibrary-cAbsoluteBlueprintID><BlueprintSetID>
            <iBlueprintLibrary-cBlueprintSetID>{}{}</iBlueprintLibrary-cBlueprintSetID>
            </BlueprintSetID>{}</iBlueprintLibrary-cAbsoluteBlueprintID></{name}>",
            text("Provider", "Me"),
            text("Product", "Mine"),
            text("BlueprintID", path),
        )
    }

    fn time(hours: i32, minutes: i32) -> String {
        format!(
            r#"<TimebandStart><t><Hours d:type="sInt32">{hours}</Hours>
            <Minutes d:type="sInt32">{minutes}</Minutes></t></TimebandStart>"#
        )
    }

    #[test]
    fn a_platform_says_where_its_people_go() {
        let render = format!(
            "<Render><r>{}</r></Render>",
            float("CrossSectionWidth", 7.6)
        );
        let parts = [
            id("PlatformCharacter", "people.xml"),
            float("EntrancePointSpacing", 15.0),
            float("EntrancePointOffset", -4.0),
            float("EditorGroundOffset", 1.5),
            render,
        ];
        let read = |class, parts: &str| {
            let section = SectionBlueprint::read(&blueprint(class, parts)).unwrap();
            section.people
        };
        let people = read("cPlatformSectionBlueprint", &parts.concat()).unwrap();
        assert_eq!(people.characters.path, "people.xml");
        assert_eq!(
            people.entrances,
            PointRow {
                spacing: 15.0,
                offset: -4.0
            }
        );
        assert_eq!((people.width, people.loading_time), (7.6, 0.0));
        assert_eq!(people.height, 1.5);
        // Too narrow to mean anything, and nobody named.
        let bare = id("PlatformCharacter", "people.xml");
        assert_eq!(read("cPlatformSectionBlueprint", &bare).unwrap().width, 4.0);
        let nobody = id("PlatformCharacter", "");
        assert_eq!(read("cPlatformSectionBlueprint", &nobody), None);
        assert_eq!(read("cLoftSectionBlueprint", &bare), None);
    }

    #[test]
    fn characters_have_shares_speeds_and_seasons() {
        let one = [
            id("PlatformCharacter", "man.xml"),
            float("PercentageUsage", 25.0),
            float("WalkGroundSpeed", 1.5),
            text("UseInWinter", "eFalse"),
            text("UseInRain", "eTrue"),
        ];
        let band = format!("<b>{}{}</b>", time(7, 30), float("DensityPercentage", 20.0));
        let parts = format!(
            "{}<PlatformCharacters><c>{}</c><c/></PlatformCharacters>
            <PopulationDensity>{band}</PopulationDensity>",
            text("AudioControl", r"Me\Mine\Crowd"),
            one.concat()
        );
        let bytes = blueprint("cPlatformCharactersBlueprint", &parts);
        let list = PlatformCharacters::read(&bytes).unwrap();
        // The one without a blueprint is left out.
        let [man] = &list.characters[..] else {
            panic!("{list:?}");
        };
        assert_eq!((man.share, man.walk_speed), (25.0, 1.5));
        assert_eq!(man.seasons, [true, true, true, false]);
        assert!(man.in_dry && man.in_rain);
        let band = DensityBand {
            from: 27_000.0,
            percent: 20.0,
        };
        assert_eq!(list.density, [band]);
        assert_eq!(list.sound, r"Me\Mine\Crowd");
    }

    #[test]
    fn gates_and_doors_have_a_side() {
        let gate = |direction| {
            let part = text("GateDirection", direction);
            let parts = format!("<PlatformGateComponentBP><g>{part}</g></PlatformGateComponentBP>");
            Gate::read(&blueprint("cPlatformGateBlueprint", &parts))
        };
        assert_eq!(gate("eGateBoth"), Some(Gate::Both));
        assert_eq!(gate("eGateInterestPoint"), Some(Gate::Interest));
        assert_eq!(gate("eElse"), None);

        let door = |side, x| {
            let parts = [text("DoorSide", side), float("OffsetX", x)].concat();
            format!("<cPassengerDoorwayDef>{parts}</cPassengerDoorwayDef>")
        };
        let parts = format!(
            "<CargoComponent><c><CargoDef>{}{}<cPassengerSeatDef/></CargoDef></c></CargoComponent>",
            door("LHS", -1.5),
            door("RHS", 1.5)
        );
        let doors = Doorway::read_all(&blueprint("cWagonBlueprint", &parts)).unwrap();
        assert_eq!(doors.len(), 2);
        assert!(!doors[0].right && doors[1].right);
        assert_eq!(doors[1].at, [1.5, 0.0]);
    }

    #[test]
    fn a_collision_volume_has_a_size() {
        let size = [
            float("Width", 5.0),
            float("Height", 4.0),
            float("Length", 3.0),
        ];
        let parts = format!(
            "<VolumeComponent><cCollisionVolumeComponentBlueprint>{}
            </cCollisionVolumeComponentBlueprint></VolumeComponent>",
            size.concat()
        );
        let read = |parts| Solid::read(&blueprint("cCollisionVolumeBlueprint", parts)).unwrap();
        assert_eq!(read(&parts).volume, Some([5.0, 4.0, 3.0]));
        assert_eq!(read(""), Solid::default());
    }

    #[test]
    fn what_cannot_be_read_is_an_error() {
        assert!(PlatformCharacters::read(b"<cWrong/>").is_err());
        assert!(Doorway::read_all(b"SERZ").is_err());
        assert_eq!(Gate::read(b"\xff\xfe"), None);
        assert!(Solid::read(b"<cWrong/>").is_err());
    }
}
