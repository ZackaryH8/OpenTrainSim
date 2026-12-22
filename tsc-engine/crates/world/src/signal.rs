//! Signals: what the route says about each one and what its blueprint says (spec:
//! `signalling.md`, "Data: blueprint and route").

use crate::blueprint::ObjectBlueprint;
use crate::view::{View, read};
use crate::{Error, Guid};

/// What the track network says about one signal, besides where its links are.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SignalData {
    /// Free text a route builder gave the signal (`ClientData`).
    pub client_data: String,
    /// `CurrentControlMode`: 0 automatic, 1 controlled, 2 controlled with call on.
    pub control_mode: i32,
    pub aspect_limiting_speed: f32,
    /// The records of links 1 and up, in order (`LinkData`).
    pub links: Vec<LinkData>,
}

/// What the route sets for one link of a signal, other than its first.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LinkData {
    /// The route indicator's letters (`Indicator`).
    pub indicator: String,
    /// 0 for `eNone`.
    pub approach_control: i32,
    /// As the file has it; 0 for none.
    pub speed_limit: i32,
    pub limit_to_yellow: bool,
}

/// A signal's blueprint.
#[derive(Debug, Clone, PartialEq)]
pub struct SignalBlueprint {
    /// `NumberOfTrackLinks`: how many links the signal has, placed or not.
    pub links: u32,
    /// Trains stop at it when it shows stop.
    pub stopping: bool,
    /// 0 none, 1 feathered, 2 theatre, 3 speed.
    pub junction_type: i32,
    /// 0 automatic, 1 controlled, 2 controlled with call on.
    pub control_mode: i32,
    /// The script, relative to `Assets`.
    pub script: Option<String>,
    /// The model and the children, such as heads and route indicators.
    pub object: ObjectBlueprint,
}

impl SignalBlueprint {
    /// `None` inside if the blueprint is of something that is not a signal.
    pub fn read(bytes: &[u8]) -> Result<Option<Self>, Error> {
        let object = ObjectBlueprint::read(bytes)?;
        read(bytes, |root| {
            let blueprint = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let parts = || blueprint.direct_objects().flat_map(View::direct_objects);
            let Some(signal) = parts().find(|part| part.class() == "cSignalComponentBlueprint")
            else {
                return Ok(Signal(None));
            };
            let script = parts()
                .find(|part| part.class() == "cScriptComponentBlueprint")
                .and_then(|part| part.find_text("Name"))
                .filter(|name| !name.is_empty())
                .map(str::to_owned);
            Ok(Signal(Some(Self {
                links: signal.find_i32("NumberOfTrackLinks").unwrap_or(1).max(0) as u32,
                stopping: signal.find_text("Stopping") == Some("eTrue"),
                junction_type: junction_type(signal.find_text("JunctionSignalType")),
                control_mode: control_mode(signal.find_text("ControlMode")),
                script,
                object: object.clone(),
            })))
        })
        .map(|Signal(signal)| signal)
    }
}

#[derive(Default)]
struct Signal(Option<SignalBlueprint>);

fn junction_type(name: Option<&str>) -> i32 {
    match name {
        Some("eJunctionTypeFeathered") => 1,
        Some("eJunctionTypeTheatre") => 2,
        Some("eJunctionTypeSpeed") => 3,
        _ => 0,
    }
}

fn control_mode(name: Option<&str>) -> i32 {
    match name {
        Some("eControlModeControlled") => 1,
        Some("eControlModeControlledCallOn") => 2,
        _ => 0,
    }
}

/// The signal component of a placed object, if it has one.
pub(crate) fn read_data(entity: View) -> Option<SignalData> {
    let component = entity
        .objects("Component")
        .find(|component| component.class().ends_with("cSignalComponent"))?;
    Some(SignalData {
        client_data: component
            .find_text("ClientData")
            .unwrap_or_default()
            .to_owned(),
        control_mode: control_mode(component.find_text("CurrentControlMode")),
        aspect_limiting_speed: component.find_i32("AspectLimitingSpeed").unwrap_or(0) as f32,
        links: component
            .objects("LinkData")
            .map(|link| LinkData {
                indicator: link.find_text("Indicator").unwrap_or_default().to_owned(),
                // ASSUMPTION(Q82): only `eNone` is in the shipped routes.
                approach_control: i32::from(
                    link.find_text("ApproachControl")
                        .is_some_and(|name| name != "eNone"),
                ),
                speed_limit: link.find_i32("SpeedLimit").unwrap_or(0),
                limit_to_yellow: link.flag("LimitToYellow"),
            })
            .collect(),
    })
}

/// Names a signal as scripts see it (`GetId`).
pub fn signal_name(id: Guid) -> String {
    id.to_string()
}
