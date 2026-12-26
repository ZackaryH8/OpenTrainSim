//! What the route map looks like (`c2DMapBluePrint`, spec: `route-map.md`).

use crate::view::{View, read};
use crate::{Error, Rgb};

/// The pictures signals are drawn with, in the game's numbering (its order in the file).
const SIGNALS: [&str; 19] = [
    "SignalRed",
    "SignalAmber",
    "SignalGreen",
    "SignalFailed",
    "SignalAutoRed",
    "SignalAutoYell",
    "SignalAutoDblYell",
    "SignalAutoGreen",
    "SignalCtrlInactive",
    "SignalCtrlRed",
    "SignalCtrlYell",
    "SignalCtrlDblYell",
    "SignalCtrlGreen",
    "SignalCallOnInactive",
    "SignalCallOnRed",
    "SignalCallOnYell",
    "SignalCallOnDblYell",
    "SignalCallOnGreen",
    "SignalCallOn",
];

/// A size on the screen that goes with the scale of the map, as the `x` of 1:x.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MapSize {
    /// Pixels at scales up to `large_until`, and from `small_from` on.
    pub largest: f32,
    pub smallest: f32,
    pub large_until: f32,
    pub small_from: f32,
}

impl MapSize {
    fn read(view: View) -> Self {
        let number = |name| view.find_f32(name).unwrap_or(0.0);
        Self {
            largest: number("MaxPxSize"),
            smallest: number("MinPxSize"),
            large_until: number("ScaleAtMaxSize"),
            small_from: number("ScaleAtMinSize"),
        }
    }

    /// Pixels at 1:`scale`. The lower bound is applied before the upper one, which matters for
    /// the shipped track: its two scales are the wrong way round.
    pub fn at(&self, scale: f32) -> f32 {
        let along = share(scale, self.large_until, self.small_from);
        self.largest + (self.smallest - self.largest) * along
    }
}

/// How far `scale` is from `from` to `to`, kept between them. 0 if they are the same.
fn share(scale: f32, from: f32, to: f32) -> f32 {
    let span = to - from;
    if span == 0.0 {
        return 0.0;
    }
    (scale.max(from).min(to) - from) / span
}

/// A picture on the map.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MapSprite {
    /// Half of its width and height.
    pub size: MapSize,
    /// It is solid up to the first scale and gone from the second on.
    pub fade: [f32; 2],
    /// Where its text starts from its middle, pixels.
    pub text_offset: [f32; 2],
    /// A texture name with its folder. `None` draws nothing.
    pub texture: Option<String>,
    /// The texture under the pointer or when selected.
    pub highlighted: Option<String>,
}

impl MapSprite {
    /// How solid it is at 1:`scale`, 0 to 1.
    pub fn alpha(&self, scale: f32) -> f32 {
        1.0 - share(scale, self.fade[0], self.fade[1])
    }

    fn read(view: View) -> Self {
        let number = |view: View, name| view.find_f32(name).unwrap_or(0.0);
        let name = |field| {
            view.find_text(field)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
        };
        Self {
            size: MapSize::read(view),
            fade: [
                number(view, "ScaleAtAlphaedIn"),
                number(view, "ScaleAtAlphaedOut"),
            ],
            text_offset: view.find("TextOffset").map_or([0.0; 2], |offset| {
                [number(offset, "X"), number(offset, "Y")]
            }),
            texture: name("TextureIDUnhighlighted"),
            highlighted: name("TextureIDHighlighted"),
        }
    }
}

/// What is taken on or put off at a transfer point (`CargoType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cargo {
    Container,
    Bulk,
    Coal,
    Diesel,
    Water,
}

impl Cargo {
    /// Reads it from the blueprint of a transfer point. `None` if it says nothing known.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let name = read(bytes, |root| {
            let object = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let component = object.object("TransferPointComponent")?;
            Ok(component.text("CargoType")?.to_owned())
        });
        Some(match name.ok()?.as_str() {
            "FreightContainer" => Self::Container,
            "FreightBulk" => Self::Bulk,
            "FreightFuelCoal" => Self::Coal,
            "FreightFuelDiesel" => Self::Diesel,
            "FreightFuelWater" => Self::Water,
            _ => return None,
        })
    }
}

/// How the map draws everything on it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MapBlueprint {
    pub track: MapSize,
    /// Indexed by the game's number for the state shown.
    pub signals: Vec<MapSprite>,
    pub milepost: MapSprite,
    pub whistle: MapSprite,
    pub player_train: MapSprite,
    pub player_carriage: MapSprite,
    /// The same for the other trains.
    pub other_train: MapSprite,
    pub other_carriage: MapSprite,
    pub diesel: MapSprite,
    pub coal: MapSprite,
    pub container: MapSprite,
    pub bulk: MapSprite,
    pub water: MapSprite,
    pub portal: MapSprite,
    pub junction: MapSprite,
    pub stopping: MapSprite,
    /// The way points are set: pixels added to the width of the track, and the colour.
    pub junction_line: (f32, Rgb),
}

impl MapBlueprint {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let map = root
                .expect("cBlueprintLoader")?
                .object("Blueprint")?
                .expect("c2DMapBluePrint")?;
            // A picture the blueprint leaves out is empty, and so never drawn.
            let sprite = |name| map.find(name).map(MapSprite::read).unwrap_or_default();
            let signals = map.object("SignalDescriptor")?;
            let line = map.find("JctLineDescriptor");
            Ok(Self {
                track: MapSize::read(map.object("TrackDescriptor")?),
                signals: SIGNALS
                    .iter()
                    .map(|name| signals.find(name).map(MapSprite::read).unwrap_or_default())
                    .collect(),
                milepost: sprite("MilepostDescriptor"),
                whistle: sprite("WhistleSignDescriptor"),
                player_train: sprite("PlayerTrainDescriptor"),
                player_carriage: sprite("PlayerCarriageDescriptor"),
                other_train: sprite("AITrainDescriptor"),
                other_carriage: sprite("AICarriageDescriptor"),
                diesel: sprite("DieselFuelPointDescriptor"),
                coal: sprite("CoalFuelPointDescriptor"),
                container: sprite("ContainerPointDescriptor"),
                bulk: sprite("BulkFreightPointDescriptor"),
                water: sprite("WaterPointDescriptor"),
                portal: sprite("PortalDescriptor"),
                junction: sprite("JunctionDescriptor"),
                stopping: sprite("StoppingPointDescriptor"),
                junction_line: (
                    line.and_then(|line| line.find_f32("Width")).unwrap_or(0.0),
                    line.and_then(|line| line.find("Colour"))
                        .map_or([0.0; 3], |colour| {
                            ["Red", "Green", "Blue"]
                                .map(|part| colour.find_f32(part).unwrap_or(0.0))
                        }),
                ),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPRITE: &str = r#"<cSpriteDescriptor>
        <MaxPxSize d:type="sFloat32">16</MaxPxSize><MinPxSize d:type="sFloat32">4</MinPxSize>
        <ScaleAtMaxSize d:type="sFloat32">4000</ScaleAtMaxSize>
        <ScaleAtMinSize d:type="sFloat32">8000</ScaleAtMinSize>
        <ScaleAtAlphaedIn d:type="sFloat32">20000</ScaleAtAlphaedIn>
        <ScaleAtAlphaedOut d:type="sFloat32">25000</ScaleAtAlphaedOut>
        <TextOffset><cRVector2><X d:type="sFloat32">-7</X><Y d:type="sFloat32">-5</Y></cRVector2></TextOffset>
        <TextureIDUnhighlighted d:type="cDeltaString">A\Map\[00]red</TextureIDUnhighlighted>
        <TextureIDHighlighted d:type="cDeltaString"></TextureIDHighlighted></cSpriteDescriptor>"#;

    #[test]
    fn reads_pictures_and_lines() {
        let xml = format!(
            r#"<cBlueprintLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta"><Blueprint>
            <c2DMapBluePrint><TrackDescriptor><cTrackDescriptor>
            <MaxPxSize d:type="sFloat32">4</MaxPxSize></cTrackDescriptor></TrackDescriptor>
            <SignalDescriptor><cSignalDescriptor><SignalAmber>{SPRITE}</SignalAmber>
            </cSignalDescriptor></SignalDescriptor>
            <MilepostDescriptor>{SPRITE}</MilepostDescriptor>
            <JctLineDescriptor><cLineDescriptor><Width d:type="sFloat32">1</Width>
            <Colour><cHcColour><Red d:type="sFloat32">0.5</Red></cHcColour></Colour>
            </cLineDescriptor></JctLineDescriptor></c2DMapBluePrint></Blueprint></cBlueprintLoader>"#
        );
        let map = MapBlueprint::read(xml.as_bytes()).unwrap();
        assert_eq!(map.track.largest, 4.0);
        assert_eq!(map.signals.len(), SIGNALS.len());
        assert_eq!(map.signals[1], map.milepost);
        assert_eq!(map.signals[0], MapSprite::default());
        assert_eq!(map.milepost.texture.as_deref(), Some(r"A\Map\[00]red"));
        assert_eq!(map.milepost.highlighted, None);
        assert_eq!(map.milepost.text_offset, [-7.0, -5.0]);
        assert_eq!(map.junction_line, (1.0, [0.5, 0.0, 0.0]));
        // Not a map.
        assert!(MapBlueprint::read(b"<cBlueprintLoader/>").is_err());
    }

    #[test]
    fn reads_what_a_transfer_point_is_for() {
        let xml = |cargo: &str| {
            format!(
                r#"<cBlueprintLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta"><Blueprint>
                <cTransferPointBlueprint><TransferPointComponent>
                <cTransferPointComponentBlueprint><CargoType d:type="cDeltaString">{cargo}</CargoType>
                </cTransferPointComponentBlueprint></TransferPointComponent>
                </cTransferPointBlueprint></Blueprint></cBlueprintLoader>"#
            )
        };
        let read = |cargo| Cargo::read(xml(cargo).as_bytes());
        assert_eq!(read("FreightFuelDiesel"), Some(Cargo::Diesel));
        assert_eq!(read("Passengers"), None);
        assert_eq!(Cargo::read(b""), None);
    }

    #[test]
    fn sizes_shrink_and_fade_with_the_scale() {
        let size = MapSize {
            largest: 16.0,
            smallest: 4.0,
            large_until: 4000.0,
            small_from: 8000.0,
        };
        assert_eq!(
            [1000.0, 6000.0, 90_000.0].map(|scale| size.at(scale)),
            [16.0, 10.0, 4.0]
        );
        let sprite = MapSprite {
            fade: [2000.0, 5000.0],
            ..MapSprite::default()
        };
        assert_eq!(
            [1000.0, 3500.0, 5000.0].map(|scale| sprite.alpha(scale)),
            [1.0, 0.5, 0.0]
        );
        // The shipped track's scales are the wrong way round: always the smallest.
        let track = MapSize {
            largest: 4.0,
            smallest: 1.0,
            large_until: 10_000.0,
            small_from: 2000.0,
        };
        assert_eq!([100.0, 5000.0, 1e6].map(|scale| track.at(scale)), [1.0; 3]);
        // An empty picture divides by nothing.
        assert_eq!(MapSprite::default().size.at(5.0), 0.0);
    }
}
