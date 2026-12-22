use crate::view::{View, read};
use crate::{BlueprintId, Error};

/// What an object is made of, from its blueprint (spec: `bin-blueprint.md`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ObjectBlueprint {
    /// The class in the file, such as `cSceneryBlueprint`.
    pub class: String,
    /// The model, relative to `Assets`, with `\` between folders and no ending. There may be a
    /// number in brackets before the file name that is not part of it.
    pub geometry: Option<String>,
    /// The animation the object plays all the time (the first of its `AnimSet`), relative to
    /// `Assets` with no ending.
    pub animation: Option<String>,
    /// The `AnimSet` entries that scripts move by name: (`AnimationID`, the animation's path).
    pub named_animations: Vec<(String, String)>,
    /// Set if the object shows the time of day.
    pub clock: Option<Clock>,
    /// The model is only seen from inside (`ViewType` `InternalView`).
    pub internal_view: bool,
    pub children: Vec<Child>,
}

/// How an object shows the time of day.
#[derive(Debug, Clone, PartialEq)]
pub enum Clock {
    /// The hour, minute and (if there is one) second hands' animations, in that order.
    Analog(Vec<String>),
    /// Digits drawn from the named texture sets.
    Digital,
}

/// An object attached to another.
#[derive(Debug, Clone, PartialEq)]
pub struct Child {
    /// The name scripts use to address this object with calls such as `SetText`.
    pub name: String,
    pub blueprint: BlueprintId,
    /// From the child to its parent. Row vectors with the translation last, which is the same
    /// memory order as column vectors stored by column.
    pub matrix: [f32; 16],
}

impl ObjectBlueprint {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let object = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            // The fields that hold these parts have different names in some classes.
            let parts = || object.direct_objects().flat_map(View::direct_objects);
            // A level crossing's own model is the editor's marker; its children are what shows.
            let marker = object.class() == "cLevelCrossingBlueprint";
            let geometry = parts()
                .filter(|_| !marker)
                .find_map(|part| part.find_text("GeometryID"))
                .filter(|name| !name.is_empty())
                .map(str::to_owned);
            let mut animations = parts()
                .flat_map(|part| part.objects("AnimSet"))
                .filter_map(|auto| auto.find_text("AnimationName"));
            let clock = match object.class() {
                "cAnalogClockBlueprint" => Some(Clock::Analog(
                    animations.by_ref().map(str::to_owned).collect(),
                )),
                "cDigitalClockBlueprint" => Some(Clock::Digital),
                _ => None,
            };
            // A clock's animations are set from the time, not played.
            let animation = animations.find(|name| !name.is_empty()).map(str::to_owned);
            let internal_view =
                parts().any(|part| part.find_text("ViewType") == Some("InternalView"));
            let named_animations = parts()
                .flat_map(|part| part.objects("AnimSet"))
                .filter_map(|animation| {
                    let id = animation.find_text("AnimationID")?;
                    let path = animation.find_text("AnimationName")?;
                    (!id.is_empty() && !path.is_empty()).then(|| (id.to_owned(), path.to_owned()))
                })
                .collect();
            let children = parts()
                .filter(|part| part.class() == "cEntityContainerBlueprint")
                .flat_map(|container| container.objects("Children"))
                .filter_map(|child| {
                    Some(Child {
                        name: child.find_text("ChildName").unwrap_or_default().to_owned(),
                        blueprint: BlueprintId::find(child, "BlueprintID")?,
                        // RailWorks omits the matrix values when a child stands at its parent's
                        // origin. Those children still need to be loaded (notably `ExtNumbers`).
                        matrix: child.find_floats("Matrix").unwrap_or([
                            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0,
                            0.0, 1.0,
                        ]),
                    })
                })
                .collect();
            Ok(Self {
                class: object.class().to_owned(),
                geometry,
                animation,
                named_animations,
                clock,
                internal_view,
                children,
            })
        })
    }

    /// Whether the object only shows in the editor. The model of a sound, light or particle
    /// emitter is the marker the editor shows for it.
    pub fn is_editor_only(&self) -> bool {
        matches!(
            self.class.as_str(),
            "cAssetBlockBlueprint"
                | "cCollisionVolumeBlueprint"
                | "cEmitterBlueprint"
                | "cOcclusionVolumeBlueprint"
                | "cPlatformGateBlueprint"
                | "cPointLightBlueprint"
                | "cPortalBlueprint"
                | "cSoundBlueprint"
                | "cSpotLightBlueprint"
                | "cTrackMarkerBlueprint"
        )
    }
}

/// What is drawn along a ribbon (spec: `track.md`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SectionBlueprint {
    /// The cross-section file, relative to `Assets`, with `\` between folders and no ending.
    /// `None` for pieces that are models, such as road junctions.
    pub cross_section: Option<String>,
    pub editor_only: bool,
    /// The track sound blueprint where the ribbon names none (`DefaultBedRumbleSound`).
    pub default_rumble: Option<BlueprintId>,
    /// The cross-section used in junctions: ballast without sleepers, and one rail.
    pub junction_section: Option<String>,
    /// `JunctionProperties`, on track.
    pub junction: Option<JunctionProperties>,
}

/// How a track section's junctions are built.
#[derive(Debug, Clone, PartialEq)]
pub struct JunctionProperties {
    pub rail_width: f32,
    /// Metres between timbers.
    pub sleeper_pitch: f32,
    /// How far a timber reaches past an outer rail.
    pub sleeper_overhang: f32,
    /// Half the width of a timber.
    pub sleeper_width: f32,
    pub sleeper_max_length: f32,
    /// A texture name with its folder, as in a cross-section.
    pub sleeper_texture: String,
    /// The part of the texture that is one timber: along it, then across it.
    pub sleeper_u: [f32; 2],
    pub sleeper_v: [f32; 2],
}

impl JunctionProperties {
    fn read(element: View) -> Option<Self> {
        let number = |name| element.find_f32(name);
        Some(Self {
            rail_width: number("RailWidth")?,
            sleeper_pitch: number("SleeperPitch")?,
            sleeper_overhang: number("SleeperGaugeExt")?,
            sleeper_width: number("SleeperWidth")?,
            sleeper_max_length: number("SleeperMaxLength")?,
            sleeper_texture: element.find_text("SleeperTextureID")?.to_owned(),
            sleeper_u: [number("SleeperMinU")?, number("SleeperMaxU")?],
            sleeper_v: [number("SleeperMinV")?, number("SleeperMaxV")?],
        })
    }
}

impl SectionBlueprint {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let object = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let default_rumble = BlueprintId::find(object, "DefaultBedRumbleSound");
            let Some(render) = object.find("Render") else {
                return Ok(Self {
                    default_rumble,
                    ..Self::default()
                });
            };
            Ok(Self {
                cross_section: render
                    .find_text("CrossSectionID")
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned),
                editor_only: render.find_text("EditorOnly") == Some("eTrue"),
                default_rumble,
                junction_section: render
                    .find_text("CrossSectionCapID")
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned),
                junction: object
                    .find("JunctionProperties")
                    .and_then(JunctionProperties::read),
            })
        })
    }
}

/// What a stretch of track sounds like (`cTrackSoundBlueprint`), as far as the rail joints go.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TrackSoundBlueprint {
    /// `DistancebetweenJoints`, metres. 0 for none.
    pub joint_distance: f32,
    /// `JunctionClatterDistance`, metres.
    pub clatter_distance: f32,
}

impl TrackSoundBlueprint {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let object = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            Ok(Self {
                joint_distance: object.find_f32("DistancebetweenJoints").unwrap_or(0.0),
                clatter_distance: object.find_f32("JunctionClatterDistance").unwrap_or(0.0),
            })
        })
    }
}

/// `cSoundComponentBlueprint::eSoundComponentType`, with the game's numbering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SoundPlace {
    Ambient = 0,
    /// Heard at the camera while it is in this vehicle's cab.
    Cab = 1,
    /// Heard at the camera while it is in this vehicle's passenger view.
    Passenger = 2,
    /// Heard from where it sits on the vehicle.
    #[default]
    RailVehicle = 3,
}

/// A sound blueprint (`cSoundBlueprint`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundBlueprint {
    /// The sound control file: `ProxyName`, relative to `Assets` with `\` between folders and no
    /// ending (spec: `sound.md`).
    pub proxy: String,
    pub place: SoundPlace,
}

/// A sound blueprint, or `None` for other classes and for one with no control file.
pub fn read_sound_blueprint(bytes: &[u8]) -> Result<Option<SoundBlueprint>, Error> {
    read(bytes, |root| {
        let object = root.expect("cBlueprintLoader")?.object("Blueprint")?;
        let Some(component) = Some(object)
            .filter(|object| object.class() == "cSoundBlueprint")
            .and_then(|object| object.find("SoundComponent"))
        else {
            return Ok(None);
        };
        let place = match component.find_text("Type") {
            Some("Ambient") => SoundPlace::Ambient,
            Some("Cab") => SoundPlace::Cab,
            Some("Passenger") => SoundPlace::Passenger,
            _ => SoundPlace::RailVehicle,
        };
        Ok(component
            .find_text("ProxyName")
            .filter(|name| !name.is_empty())
            .map(|proxy| SoundBlueprint {
                proxy: proxy.to_owned(),
                place,
            }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::floats;

    #[test]
    fn parts_are_found_whatever_their_fields_are_called() {
        let id = |path: &str| {
            format!(
                "<BlueprintID><a><BlueprintSetID><b><Provider>P</Provider><Product>Q</Product>\
                 </b></BlueprintSetID><BlueprintID>{path}</BlueprintID></a></BlueprintID>"
            )
        };
        let matrix: Vec<f32> = (0..16u8).map(f32::from).collect();
        let xml = format!(
            r#"<cBlueprintLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta"><Blueprint>
            <cSignalBlueprint>
                <_object><cSceneryRenderBlueprint><GeometryID>P\Q\[00]Post</GeometryID>
                </cSceneryRenderBlueprint></_object>
                <_container><cEntityContainerBlueprint><Children>
                    <c>{}{}</c><c>{}</c>
                </Children></cEntityContainerBlueprint></_container>
            </cSignalBlueprint></Blueprint></cBlueprintLoader>"#,
            id("lamp.xml"),
            floats("Matrix", &matrix),
            id(""),
        );
        let blueprint = ObjectBlueprint::read(xml.as_bytes()).unwrap();
        assert_eq!(blueprint.class, "cSignalBlueprint");
        assert_eq!(blueprint.geometry.as_deref(), Some(r"P\Q\[00]Post"));
        assert_eq!(blueprint.children.len(), 1);
        assert_eq!(blueprint.children[0].blueprint.path, "lamp.xml");
        assert_eq!(blueprint.children[0].matrix[13], 13.0);
        assert!(!blueprint.is_editor_only());
    }

    #[test]
    fn sections_name_their_outline() {
        let read = |render: &str| {
            let xml = format!(
                r#"<cBlueprintLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta"><Blueprint>
                <cTrackSectionBlueprint>{render}</cTrackSectionBlueprint></Blueprint>
                </cBlueprintLoader>"#
            );
            SectionBlueprint::read(xml.as_bytes()).unwrap()
        };
        let section = read(
            r"<Render><cSectionRenderBlueprint><CrossSectionID>P\Q\Track</CrossSectionID>
            <EditorOnly>eTrue</EditorOnly></cSectionRenderBlueprint></Render>",
        );
        assert_eq!(section.cross_section.as_deref(), Some(r"P\Q\Track"));
        assert!(section.editor_only);
        assert_eq!(read(""), SectionBlueprint::default());
    }
}
