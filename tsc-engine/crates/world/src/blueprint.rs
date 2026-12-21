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
    pub children: Vec<Child>,
}

/// An object attached to another.
#[derive(Debug, Clone, PartialEq)]
pub struct Child {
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
            let geometry = parts()
                .find_map(|part| part.find_text("GeometryID"))
                .filter(|name| !name.is_empty())
                .map(str::to_owned);
            let animation = parts()
                .flat_map(|part| part.objects("AnimSet"))
                .find_map(|auto| auto.find_text("AnimationName"))
                .filter(|name| !name.is_empty())
                .map(str::to_owned);
            let children = parts()
                .filter(|part| part.class() == "cEntityContainerBlueprint")
                .flat_map(|container| container.objects("Children"))
                .filter_map(|child| {
                    Some(Child {
                        blueprint: BlueprintId::find(child, "BlueprintID")?,
                        matrix: child.find_floats("Matrix")?,
                    })
                })
                .collect();
            Ok(Self {
                class: object.class().to_owned(),
                geometry,
                animation,
                children,
            })
        })
    }

    /// Whether the object only shows in the editor.
    pub fn is_editor_only(&self) -> bool {
        matches!(
            self.class.as_str(),
            "cAssetBlockBlueprint"
                | "cCollisionVolumeBlueprint"
                | "cOcclusionVolumeBlueprint"
                | "cPlatformGateBlueprint"
                | "cPortalBlueprint"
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
