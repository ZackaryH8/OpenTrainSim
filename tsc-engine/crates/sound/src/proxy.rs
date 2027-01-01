//! Sound control files (`.proxybin` and the `.proxyxml` next to them; spec: `formats/proxy.md`).

use std::collections::HashMap;
use std::fmt;

use serz::lookup::{self, Ids};
use serz::{Element, Node};

use crate::curve::Curve;

#[derive(Debug)]
pub enum ProxyError {
    Serz(serz::Error),
    Xml(serz::XmlError),
    NotUtf8,
    Empty,
    /// The root is not `kLoud::cProxyControlLoader` with a control in it.
    NoControl,
}

impl fmt::Display for ProxyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Serz(e) => write!(f, "{e}"),
            Self::Xml(e) => write!(f, "{e}"),
            Self::NotUtf8 => f.write_str("not UTF-8"),
            Self::Empty => f.write_str("the file is empty"),
            Self::NoControl => f.write_str("no sound control in the file"),
        }
    }
}

impl std::error::Error for ProxyError {}

/// `ProxyControlRevision`. It selects how attenuation is done (IDA `kLoud::cProxy` at
/// 0x1807b4d00 and the source set-up at 0x1807b33a0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Revision {
    /// `eLegacyCompatibility` (0, and what a file without the field has): the sample's own
    /// start and end distances do the attenuation, with a roll-off of 1.5.
    Legacy,
    /// `eVersion2` (1): the sample only has a reference distance, the roll-off is 1 and the
    /// modifier chains (`ListenerDistanceSquared`) shape the rest.
    #[default]
    Version2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayState(u8);

impl PlayState {
    pub const INSIDE: u8 = 1;
    pub const OUTSIDE: u8 = 2;
    pub const BOTH: Self = Self(3);
    pub const INSIDE_ONLY: Self = Self(Self::INSIDE);
    pub const OUTSIDE_ONLY: Self = Self(Self::OUTSIDE);

    fn parse(text: &str) -> Self {
        match text {
            "INSIDE" => Self(Self::INSIDE),
            "OUTSIDE" => Self(Self::OUTSIDE),
            _ => Self::BOTH,
        }
    }

    /// Whether sounds of this play state go through the environment effects: every state but
    /// INSIDE alone (IDA: the loader stores the enum, 0 for INSIDE, and passes "not 0").
    pub fn effects(self) -> bool {
        self.0 != Self::INSIDE
    }

    /// Whether this play state allows playing while the listener is in the cab (`inside`) or not.
    pub fn allows(self, inside: bool) -> bool {
        self.0 & if inside { Self::INSIDE } else { Self::OUTSIDE } != 0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SoundKind {
    /// One sample.
    Single,
    /// One of several, picked by likelihood.
    Random,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub name: String,
    pub kind: SoundKind,
    pub looped: bool,
    pub priority: u32,
    pub volume: f32,
    pub volume_variation: f32,
    pub pitch: f32,
    pub pitch_variation: f32,
    /// `AttenuationStartDist`: metres of full volume.
    pub start_distance: f32,
    /// `NoFutherAttenuationDist` (spelt so in the files).
    pub end_distance: f32,
    pub group: Option<usize>,
    /// Likelihood and file (relative to `Assets`) of each sample; one entry for a single sample.
    pub samples: Vec<(f32, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModifierKind {
    Volume,
    Pitch,
    /// Multiplies the volume by the controller's value as it is.
    LinearVolume,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Modifier {
    pub kind: ModifierKind,
    pub controller: String,
    /// Looks the controller up in the global bank instead of the proxy's own.
    pub global: bool,
    /// A modifier without a curve does nothing.
    pub curve: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Chain {
    pub name: String,
    pub modifiers: Vec<Modifier>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupAction {
    RejectNew,
    StopOldest,
    StopNewest,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: String,
    pub max_instances: u32,
    pub action: GroupAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    ValueInRange,
    ValueIsChangingUp,
    ValueIsChangingDown,
    ValueIsChanging,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Loop {
    pub name: String,
    pub play_state: PlayState,
    pub sound: Option<usize>,
    pub chain: Option<usize>,
    pub controller: String,
    pub condition: Condition,
    pub start: f32,
    pub end: f32,
    /// Seconds a changing value keeps the sound going after it stops changing.
    pub gate_time: f32,
    pub group: Option<usize>,
}

/// `kLoud::eTriggerType`, with the game's numbering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    ValueIncreasePast = 0,
    ValueDecreasePast = 1,
    ValueMovesPast = 2,
    ValueIsChangingUp = 3,
    ValueIsChangingDown = 4,
    ValueIsChanging = 5,
    EveryTriggerValueIncreasing = 6,
    EveryTriggerValueDecreasing = 7,
    EveryTriggerValueMovingPast = 8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Oneshot {
    pub name: String,
    pub play_state: PlayState,
    pub sound: Option<usize>,
    pub chain: Option<usize>,
    pub controller: String,
    pub trigger: Trigger,
    pub value: f32,
    pub gate_time: f32,
    pub group: Option<usize>,
}

/// An ambient sound (`cAmbientSoundLooped` or `cAmbientSoundRandomOneshot`): played when the
/// weather, season and time of day allow it (IDA `0x180d25780`).
#[derive(Debug, Clone, PartialEq)]
pub struct Ambient {
    pub play_state: PlayState,
    pub sound: Option<usize>,
    pub chain: Option<usize>,
    /// Clear, Overcast, Rain, Storm.
    pub weathers: [bool; 4],
    /// Spring, Summer, Autumn, Winter.
    pub seasons: [bool; 4],
    /// Random oneshots: seconds between sounds, and the spread (plus or minus) of that.
    pub delay: f32,
    pub delay_variation: f32,
    /// Minutes since midnight, both ends included: `hour * 60 + minute`.
    pub start_minute: u32,
    pub end_minute: u32,
    /// Looped sounds only: with a controller named, the sound plays while it is in the range.
    pub controller: String,
    pub start: f32,
    pub end: f32,
}

impl Ambient {
    /// Whether the weather (`Weather_Type`), season (`Current_Season`) and minute of the day allow
    /// the sound. Weather and season outside 0 to 3 allow nothing.
    pub fn allows(&self, minute: u32, weather: i32, season: i32) -> bool {
        let season_ok = usize::try_from(season)
            .ok()
            .and_then(|i| self.seasons.get(i))
            .copied()
            .unwrap_or(false);
        let weather_ok = usize::try_from(weather)
            .ok()
            .and_then(|i| self.weathers.get(i))
            .copied()
            .unwrap_or(false);
        season_ok && weather_ok && minute >= self.start_minute && minute <= self.end_minute
    }
}

/// A sound control: everything one object (a vehicle, a bogie, a stretch of scenery) can play.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProxyControl {
    /// `cDieselAudioControl`, `cGenericAudioControl`, `cAmbientAudioControl`, ...
    pub class: String,
    pub revision: Revision,
    /// Metres from the listener at which the control is awake.
    pub activation_distance: f32,
    /// Metres from one chuff to the next, for a `cSteamAudioControl`.
    pub chuff_spacing: Option<f32>,
    pub sounds: Vec<Sound>,
    pub curves: Vec<Curve>,
    pub chains: Vec<Chain>,
    pub groups: Vec<Group>,
    pub loops: Vec<Loop>,
    pub oneshots: Vec<Oneshot>,
    pub ambient_loops: Vec<Ambient>,
    pub ambient_oneshots: Vec<Ambient>,
}

impl ProxyControl {
    /// Reads either form of the file. A binary file that a text-mode copy damaged (every byte 10
    /// followed by an extra 13) is repaired. An empty `.proxybin` is an error: read its
    /// `.proxyxml` instead.
    pub fn read(bytes: &[u8]) -> Result<Self, ProxyError> {
        if bytes.is_empty() {
            return Err(ProxyError::Empty);
        }
        let document = if bytes.starts_with(b"SERZ") {
            match serz::read(bytes) {
                Ok(d) => d,
                Err(first) => {
                    let mut fixed = Vec::with_capacity(bytes.len());
                    let mut i = 0;
                    while i < bytes.len() {
                        if bytes[i] == 13 && bytes.get(i + 1) == Some(&10) {
                            i += 1;
                        }
                        fixed.push(bytes[i]);
                        i += 1;
                    }
                    serz::read(&fixed).map_err(|_| ProxyError::Serz(first))?
                }
            }
        } else {
            let text = std::str::from_utf8(bytes).map_err(|_| ProxyError::NotUtf8)?;
            serz::read_xml(text).map_err(ProxyError::Xml)?
        };
        let document = document.ok_or(ProxyError::Empty)?;
        Self::from_root(&document.root)
    }

    fn from_root(root: &Element) -> Result<Self, ProxyError> {
        let ids = Ids::new(root);
        let control = ids
            .object(root, "ProxyControl")
            .or_else(|| lookup::elements(root).next())
            .ok_or(ProxyError::NoControl)?;
        Ok(Reader { ids: &ids }.control(control))
    }
}

struct Reader<'a> {
    ids: &'a Ids<'a>,
}

impl<'a> Reader<'a> {
    fn list(&self, e: &'a Element, field: &str) -> Vec<&'a Element> {
        lookup::list(e, field)
            .map(|l| self.ids.objects(l).collect())
            .unwrap_or_default()
    }

    /// Index of the element a reference field points at, in `list`.
    fn index(e: &Element, field: &str, ids: &HashMap<u32, usize>) -> Option<usize> {
        match lookup::field(e, field)? {
            Node::Reference { id, .. } => ids.get(id).copied(),
            _ => None,
        }
    }

    fn map(items: &[&Element]) -> HashMap<u32, usize> {
        items
            .iter()
            .enumerate()
            .filter(|(_, e)| e.id != 0)
            .map(|(i, e)| (e.id, i))
            .collect()
    }

    fn ambient(
        &self,
        a: &Element,
        sounds: &HashMap<u32, usize>,
        chains: &HashMap<u32, usize>,
    ) -> Ambient {
        let f = |n: &str| lookup::value(a, n).and_then(lookup::float);
        let flags = |field: &str, names: [&str; 4]| {
            let holder = self.ids.object(a, field);
            // A missing flag list allows everything, like the file's own default of all set.
            names.map(|n| holder.and_then(|h| lookup::boolean(h, n)).unwrap_or(true))
        };
        let number = |n: &str| {
            lookup::value(a, n)
                .and_then(lookup::integer)
                .unwrap_or(0)
                .clamp(0, 1_000_000) as u32
        };
        Ambient {
            play_state: PlayState::parse(lookup::text(a, "PlayState").unwrap_or_default()),
            sound: Self::index(a, "Sound", sounds),
            chain: Self::index(a, "ModifierChain", chains),
            weathers: flags("Weathers", ["Clear", "Overcast", "Rain", "Storm"]),
            seasons: flags("Seasons", ["Spring", "Summer", "Autumn", "Winter"]),
            delay: f("Delay").unwrap_or(0.0),
            delay_variation: f("RandomDelayVariation").unwrap_or(0.0),
            start_minute: number("StartHour") * 60 + number("StartMinute"),
            end_minute: number("EndHour") * 60 + number("EndMinute"),
            controller: lookup::text(a, "ControllerName")
                .unwrap_or_default()
                .to_owned(),
            start: f("ActiveRangeStartValue").unwrap_or(0.0),
            end: f("ActiveRangeEndValue").unwrap_or(0.0),
        }
    }

    fn control(&self, e: &'a Element) -> ProxyControl {
        let f = |e: &Element, n: &str| lookup::value(e, n).and_then(lookup::float);
        let sound_items = self.list(e, "Sound");
        let curve_items = self.list(e, "Curve");
        let chain_items = self.list(e, "ModifierChain");
        let group_items = self.list(e, "InstanceGroup");
        let (sound_ids, curve_ids, chain_ids, group_ids) = (
            Self::map(&sound_items),
            Self::map(&curve_items),
            Self::map(&chain_items),
            Self::map(&group_items),
        );
        let text = |e: &Element, n: &str| lookup::text(e, n).unwrap_or_default().to_owned();
        ProxyControl {
            class: e.name.to_string(),
            revision: match lookup::text(e, "ProxyControlRevision") {
                Some("eVersion2") => Revision::Version2,
                Some(_) => Revision::Legacy,
                // A file without the field is the old revision.
                None => Revision::Legacy,
            },
            activation_distance: f(e, "ActivationDistance").unwrap_or(0.0),
            chuff_spacing: (&*e.name == "cSteamAudioControl").then(|| {
                let cylinders = lookup::value(e, "NumberOfCylinders").and_then(lookup::integer);
                let cylinders = cylinders.unwrap_or(2).clamp(1, 100) as f32;
                let wheel = f(e, "DriveWheelDiameter").unwrap_or(1.8288);
                // Each cylinder twice a turn.
                (std::f32::consts::PI * wheel / (2.0 * cylinders)).max(0.01)
            }),
            sounds: sound_items
                .iter()
                .map(|s| self.sound(s, &group_ids))
                .collect(),
            curves: curve_items
                .iter()
                .map(|c| Curve {
                    name: text(c, "Name"),
                    points: self
                        .list(c, "CurvePoint")
                        .iter()
                        .map(|p| (f(p, "X").unwrap_or(0.0), f(p, "Y").unwrap_or(0.0)))
                        .collect(),
                })
                .collect(),
            chains: chain_items
                .iter()
                .map(|c| Chain {
                    name: text(c, "Name"),
                    modifiers: self
                        .list(c, "Modifier")
                        .iter()
                        .filter_map(|m| {
                            let kind = match &*m.name {
                                "kLoud::cVolumeCurveModifier" => ModifierKind::Volume,
                                "kLoud::cPitchCurveModifier" => ModifierKind::Pitch,
                                "kLoud::cLinearVolumeModifier" => ModifierKind::LinearVolume,
                                _ => return None,
                            };
                            Some(Modifier {
                                kind,
                                controller: text(m, "ControllerName"),
                                global: lookup::boolean(m, "ControllerIsGlobal").unwrap_or(false),
                                curve: Self::index(m, "Curve", &curve_ids),
                            })
                        })
                        .collect(),
                })
                .collect(),
            groups: group_items
                .iter()
                .map(|g| Group {
                    name: text(g, "Name"),
                    max_instances: lookup::value(g, "MaximumNumberOfInstances")
                        .and_then(lookup::integer)
                        .unwrap_or(0)
                        .max(0) as u32,
                    action: match lookup::text(g, "InstanceExceededAction") {
                        Some("StopOldest") => GroupAction::StopOldest,
                        Some("StopNewest") => GroupAction::StopNewest,
                        _ => GroupAction::RejectNew,
                    },
                })
                .collect(),
            ambient_loops: self
                .list(e, "AmbientLoop")
                .iter()
                .map(|a| self.ambient(a, &sound_ids, &chain_ids))
                .collect(),
            ambient_oneshots: self
                .list(e, "AmbientRandomOneshot")
                .iter()
                .map(|a| self.ambient(a, &sound_ids, &chain_ids))
                .collect(),
            loops: self
                .list(e, "Loop")
                .iter()
                .map(|l| Loop {
                    name: text(l, "Name"),
                    play_state: PlayState::parse(&text(l, "PlayState")),
                    sound: Self::index(l, "Sound", &sound_ids),
                    chain: Self::index(l, "ModifierChain", &chain_ids),
                    controller: text(l, "ControllerName"),
                    condition: match lookup::text(l, "LoopCondition") {
                        Some("ValueIsChangingUp") => Condition::ValueIsChangingUp,
                        Some("ValueIsChangingDown") => Condition::ValueIsChangingDown,
                        Some("ValueIsChanging") => Condition::ValueIsChanging,
                        _ => Condition::ValueInRange,
                    },
                    start: f(l, "ActiveRangeStartValue").unwrap_or(0.0),
                    end: f(l, "ActiveRangeEndValue").unwrap_or(0.0),
                    gate_time: f(l, "ValueIsChangingGateTime").unwrap_or(0.0),
                    group: Self::index(l, "InstanceGroup", &group_ids),
                })
                .collect(),
            oneshots: self
                .list(e, "Oneshot")
                .iter()
                .map(|o| Oneshot {
                    name: text(o, "Name"),
                    play_state: PlayState::parse(&text(o, "PlayState")),
                    sound: Self::index(o, "Sound", &sound_ids),
                    chain: Self::index(o, "ModifierChain", &chain_ids),
                    controller: text(o, "ControllerName"),
                    trigger: match lookup::text(o, "TriggerType") {
                        Some("ValueDecreasePast") => Trigger::ValueDecreasePast,
                        Some("ValueMovesPast") => Trigger::ValueMovesPast,
                        Some("ValueIsChangingUp") => Trigger::ValueIsChangingUp,
                        Some("ValueIsChangingDown") => Trigger::ValueIsChangingDown,
                        Some("ValueIsChanging") => Trigger::ValueIsChanging,
                        Some("EveryTriggerValueIncreasing") => Trigger::EveryTriggerValueIncreasing,
                        Some("EveryTriggerValueDecreasing") => Trigger::EveryTriggerValueDecreasing,
                        Some("EveryTriggerValueMovingPast") => Trigger::EveryTriggerValueMovingPast,
                        _ => Trigger::ValueIncreasePast,
                    },
                    value: f(o, "TriggerValue").unwrap_or(0.0),
                    gate_time: f(o, "ValueIsChangingGateTime").unwrap_or(0.0),
                    group: Self::index(o, "InstanceGroup", &group_ids),
                })
                .collect(),
        }
    }

    fn sound(&self, s: &'a Element, groups: &HashMap<u32, usize>) -> Sound {
        let f = |n: &str, d: f32| lookup::value(s, n).and_then(lookup::float).unwrap_or(d);
        let file = |e: &Element| -> Option<String> {
            let id = self.ids.object(e, "Sample")?;
            lookup::text(id, "Filename").map(str::to_owned)
        };
        let (kind, samples) = if &*s.name == "kLoud::cRandomSampleSound" {
            let items = lookup::list(s, "Sample")
                .map(|l| self.ids.objects(l).collect::<Vec<_>>())
                .unwrap_or_default();
            (
                SoundKind::Random,
                items
                    .iter()
                    .filter_map(|w| {
                        let likelihood = lookup::value(w, "Likelihood")
                            .and_then(lookup::float)
                            .unwrap_or(0.0);
                        Some((likelihood, file(w)?))
                    })
                    .collect(),
            )
        } else {
            (
                SoundKind::Single,
                file(s).map(|p| (1.0, p)).into_iter().collect(),
            )
        };
        Sound {
            name: lookup::text(s, "Name").unwrap_or_default().to_owned(),
            kind,
            looped: lookup::boolean(s, "IsLooped").unwrap_or(false),
            priority: lookup::value(s, "Priority")
                .and_then(lookup::integer)
                .unwrap_or(50)
                .clamp(0, 1000) as u32,
            volume: f("BaseVolume", 1.0),
            volume_variation: f("VolumeVariation", 0.0),
            pitch: f("BasePitchShift", 1.0),
            pitch_variation: f("PitchShiftVariation", 0.0),
            start_distance: f("AttenuationStartDist", 50.0),
            end_distance: f("NoFutherAttenuationDist", f32::MAX),
            group: Self::index(s, "InstanceGroup", groups),
            samples,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<kLoud-cProxyControlLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta" d:version="1.0">
<ProxyControl><cDieselAudioControl>
<ProxyControlRevision d:type="cDeltaString">eVersion2</ProxyControlRevision>
<ActivationDistance d:type="sFloat32">2050</ActivationDistance>
<Sound>
<kLoud-cSingleSampleSound d:id="10"><Name d:type="cDeltaString">Idle</Name>
<IsLooped d:type="bool">1</IsLooped><Priority d:type="sUInt32">100</Priority>
<BaseVolume d:type="sFloat32">1</BaseVolume><VolumeVariation d:type="sFloat32">0</VolumeVariation>
<BasePitchShift d:type="sFloat32">1</BasePitchShift><PitchShiftVariation d:type="sFloat32">0.02</PitchShiftVariation>
<AttenuationStartDist d:type="sFloat32">7</AttenuationStartDist>
<NoFutherAttenuationDist d:type="sFloat32">7225</NoFutherAttenuationDist>
<InstanceGroup d:type="ref">0</InstanceGroup>
<Sample><kLoud-cSampleID><Filename d:type="cDeltaString">A\Idle.dav</Filename></kLoud-cSampleID></Sample>
</kLoud-cSingleSampleSound>
<kLoud-cRandomSampleSound d:id="11"><Name d:type="cDeltaString">Clunk</Name>
<IsLooped d:type="bool">0</IsLooped><Priority d:type="sUInt32">60</Priority>
<InstanceGroup d:type="ref">40</InstanceGroup>
<Sample>
<kLoud-cSampleWithLikelihood><Likelihood d:type="sFloat32">0.25</Likelihood>
<Sample><kLoud-cSampleID><Filename d:type="cDeltaString">A\C1.dav</Filename></kLoud-cSampleID></Sample></kLoud-cSampleWithLikelihood>
<kLoud-cSampleWithLikelihood><Likelihood d:type="sFloat32">0.75</Likelihood>
<Sample><kLoud-cSampleID><Filename d:type="cDeltaString">A\C2.dav</Filename></kLoud-cSampleID></Sample></kLoud-cSampleWithLikelihood>
</Sample>
</kLoud-cRandomSampleSound>
</Sound>
<Curve><kLoud-cCurve d:id="20"><Name d:type="cDeltaString">Down</Name><CurvePoint>
<kLoud-cRVector2><X d:type="sFloat32">0</X><Y d:type="sFloat32">1</Y></kLoud-cRVector2>
<kLoud-cRVector2><X d:type="sFloat32">1</X><Y d:type="sFloat32">0</Y></kLoud-cRVector2>
</CurvePoint></kLoud-cCurve></Curve>
<ModifierChain><kLoud-cModifierChain d:id="30"><Name d:type="cDeltaString">Idle</Name><Modifier>
<kLoud-cVolumeCurveModifier><ControllerIsGlobal d:type="bool">0</ControllerIsGlobal>
<ControllerName d:type="cDeltaString">Speed</ControllerName><Curve d:type="ref">20</Curve></kLoud-cVolumeCurveModifier>
<kLoud-cPitchCurveModifier><ControllerIsGlobal d:type="bool">0</ControllerIsGlobal>
<ControllerName d:type="cDeltaString">Speed</ControllerName><Curve d:type="ref">0</Curve></kLoud-cPitchCurveModifier>
</Modifier></kLoud-cModifierChain></ModifierChain>
<InstanceGroup><kLoud-cInstanceGroup d:id="40"><Name d:type="cDeltaString">G</Name>
<MaximumNumberOfInstances d:type="sUInt32">2</MaximumNumberOfInstances>
<InstanceExceededAction d:type="cDeltaString">StopOldest</InstanceExceededAction></kLoud-cInstanceGroup></InstanceGroup>
<Loop><kLoud-cControlledLoop d:id="50"><PlayState d:type="cDeltaString">OUTSIDE</PlayState>
<Name d:type="cDeltaString">Idle</Name><Sound d:type="ref">10</Sound><ModifierChain d:type="ref">30</ModifierChain>
<ControllerName d:type="cDeltaString">AudioRPM</ControllerName>
<LoopCondition d:type="cDeltaString">ValueInRange</LoopCondition>
<ActiveRangeStartValue d:type="sFloat32">0.5</ActiveRangeStartValue>
<ActiveRangeEndValue d:type="sFloat32">1</ActiveRangeEndValue>
<ValueIsChangingGateTime d:type="sFloat32">0</ValueIsChangingGateTime>
<InstanceGroup d:type="ref">0</InstanceGroup></kLoud-cControlledLoop></Loop>
<Oneshot><kLoud-cTriggeredOneshot d:id="60"><PlayState d:type="cDeltaString">INSIDE</PlayState>
<Sound d:type="ref">11</Sound><ModifierChain d:type="ref">0</ModifierChain>
<ControllerName d:type="cDeltaString">Brake</ControllerName>
<TriggerType d:type="cDeltaString">ValueDecreasePast</TriggerType>
<TriggerValue d:type="sFloat32">0.5</TriggerValue>
<ValueIsChangingGateTime d:type="sFloat32">0</ValueIsChangingGateTime>
<InstanceGroup d:type="ref">0</InstanceGroup></kLoud-cTriggeredOneshot></Oneshot>
</cDieselAudioControl></ProxyControl></kLoud-cProxyControlLoader>"#;

    #[test]
    fn reads_the_xml_form() {
        let c = ProxyControl::read(XML.as_bytes()).unwrap();
        assert_eq!(c.class, "cDieselAudioControl");
        assert_eq!(c.revision, Revision::Version2);
        assert_eq!(c.activation_distance, 2050.0);
        assert_eq!(c.sounds.len(), 2);
        assert_eq!(c.sounds[0].samples, vec![(1.0, "A\\Idle.dav".to_owned())]);
        assert!(c.sounds[0].looped);
        assert_eq!(c.sounds[0].end_distance, 7225.0);
        assert_eq!(c.sounds[1].kind, SoundKind::Random);
        assert_eq!(c.sounds[1].samples.len(), 2);
        assert_eq!(c.sounds[1].group, Some(0));
        assert_eq!(c.curves[0].points, vec![(0.0, 1.0), (1.0, 0.0)]);
        // A reference to 0 is none: the pitch modifier has no curve.
        assert_eq!(c.chains[0].modifiers[0].curve, Some(0));
        assert_eq!(c.chains[0].modifiers[1].curve, None);
        assert_eq!(c.groups[0].action, GroupAction::StopOldest);
        assert_eq!(c.groups[0].max_instances, 2);
        let l = &c.loops[0];
        assert_eq!((l.sound, l.chain, l.group), (Some(0), Some(0), None));
        assert_eq!(l.controller, "AudioRPM");
        assert!(l.play_state.allows(false) && !l.play_state.allows(true));
        let o = &c.oneshots[0];
        assert_eq!(o.trigger, Trigger::ValueDecreasePast);
        assert_eq!(o.sound, Some(1));
        assert!(o.play_state.allows(true) && !o.play_state.allows(false));
    }

    #[test]
    fn a_steam_engine_chuffs_by_its_wheels() {
        let spacing = |fields: &str| {
            let xml = format!(
                r#"<kLoud-cProxyControlLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta">
                <ProxyControl><cSteamAudioControl>{fields}</cSteamAudioControl></ProxyControl>
                </kLoud-cProxyControlLoader>"#
            );
            ProxyControl::read(xml.as_bytes()).unwrap().chuff_spacing
        };
        let three = r#"<DriveWheelDiameter d:type="sFloat32">2</DriveWheelDiameter>
            <NumberOfCylinders d:type="sInt32">3</NumberOfCylinders>"#;
        assert!((spacing(three).unwrap() - std::f32::consts::PI / 3.0).abs() < 1e-5);
        assert!((spacing("").unwrap() - 1.4363).abs() < 1e-3);
        let diesel = ProxyControl::read(XML.as_bytes()).unwrap();
        assert_eq!(diesel.chuff_spacing, None);
    }

    #[test]
    fn empty_and_rubbish_are_errors() {
        assert!(matches!(ProxyControl::read(b""), Err(ProxyError::Empty)));
        assert!(ProxyControl::read(b"not a file").is_err());
    }
}
