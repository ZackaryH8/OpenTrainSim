//! Signals and level crossings: what their scripts can ask and set (`Call` on a signal).
//!
//! The route supplies the numbers (links, limits, who is connected to whom); scripts set the
//! lamp states and send messages, which come out as [`Event`]s for the signalling model to route.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use lua::{LResult, Value};

use crate::args::{b, flag, int, n, num, s, text};
use crate::object::{Event, Object};

#[derive(Clone, Debug)]
pub struct SignalLink {
    /// Speed limit the link allows, m/s (`GetLinkSpeedLimit`).
    pub speed_limit: f32,
    /// Letter of the feather (junction indicator) as a character code; 0 for none.
    pub feather: u8,
    pub approach_control: i32,
    pub limited_to_yellow: i32,
    pub track_speed_limit: f32,
}

impl Default for SignalLink {
    fn default() -> Self {
        SignalLink {
            speed_limit: -1.0,
            feather: 0,
            approach_control: 0,
            limited_to_yellow: 0,
            track_speed_limit: -1.0,
        }
    }
}

#[derive(Default)]
pub struct SignalObject {
    pub id: String,
    pub links: Vec<SignalLink>,
    /// `GetConnectedLink(argument, direction, index)` answers, by those three; -1 when absent.
    pub connected: HashMap<(i32, i32, i32), i32>,
    /// `GetNextSignalState(argument, direction, link, index)` answers.
    pub next_state: HashMap<(i32, i32, i32, i32), i32>,
    /// Speed of the consist at the signal, m/s.
    pub consist_speed: f32,
    pub consist_type: i32,
    pub control_mode: i32,
    pub junction_type: i32,
    /// What the script last set.
    pub signal_state: i32,
    pub map_state: i32,
    pub map_pro_state: i32,
    pub crossing_state: i32,
    pub debug_display: bool,
    events: Vec<Event>,
}

impl SignalObject {
    pub fn new(id: &str) -> SignalObject {
        SignalObject {
            id: id.to_string(),
            ..Default::default()
        }
    }

    pub fn into_ref(self) -> Rc<RefCell<SignalObject>> {
        Rc::new(RefCell::new(self))
    }

    fn link(&self, a: &[Value]) -> Option<&SignalLink> {
        self.links.get(usize::try_from(int(a, 0)?).ok()?)
    }
}

impl Object for SignalObject {
    fn call(&mut self, _child: &str, func: &str, a: &[Value]) -> Option<LResult<Vec<Value>>> {
        let r = match func {
            "GetId" => vec![s(&self.id)],
            "GetLinkCount" => vec![n(self.links.len() as f32)],
            "GetLinkSpeedLimit" => vec![n(self.link(a).map_or(-1.0, |l| l.speed_limit))],
            "GetLinkFeatherChar" => vec![n(self.link(a).map_or(0.0, |l| f32::from(l.feather)))],
            "GetLinkApproachControl" => {
                vec![n(self.link(a).map_or(0.0, |l| l.approach_control as f32))]
            }
            "GetLinkLimitedToYellow" => {
                vec![n(self.link(a).map_or(0.0, |l| l.limited_to_yellow as f32))]
            }
            "GetTrackSpeedLimit" => vec![n(self.link(a).map_or(-1.0, |l| l.track_speed_limit))],
            "GetConnectedLink" => {
                let key = (
                    int(a, 0).unwrap_or(0),
                    int(a, 1).unwrap_or(0),
                    int(a, 2).unwrap_or(0),
                );
                vec![n(self.connected.get(&key).copied().unwrap_or(-1) as f32)]
            }
            "GetNextSignalState" => {
                let key = (
                    int(a, 0).unwrap_or(0),
                    int(a, 1).unwrap_or(0),
                    int(a, 2).unwrap_or(0),
                    int(a, 3).unwrap_or(0),
                );
                vec![n(self.next_state.get(&key).copied().unwrap_or(-1) as f32)]
            }
            "GetNextDistantState" => vec![n(-1.0)],
            "GetConsistSpeed" => vec![n(self.consist_speed)],
            "GetConsistType" => vec![n(self.consist_type as f32)],
            "GetControlMode" | "GetCurrentControlMode" => vec![n(self.control_mode as f32)],
            "GetJunctionType" => vec![n(self.junction_type as f32)],
            "GetAspectLimitingSpeed" => vec![n(-1.0)],
            "SetSignalState" => {
                self.signal_state = int(a, 0)?;
                self.events.push(Event::SignalState {
                    state: self.signal_state,
                });
                vec![]
            }
            "Set2DMapSignalState" => {
                self.map_state = int(a, 0)?;
                vec![]
            }
            "Set2DMapProSignalState" => {
                self.map_pro_state = int(a, 0)?;
                vec![]
            }
            "SetCrossingState" => {
                self.crossing_state = int(a, 0)?;
                self.events.push(Event::CrossingState {
                    state: self.crossing_state,
                });
                vec![]
            }
            // SendSignalMessage(message, argument, direction, link, index): to the next or previous signal link
            "SendSignalMessage" => {
                self.events.push(Event::SignalMessage {
                    message: int(a, 0)?,
                    parameter: text(a, 1).unwrap_or_default(),
                    direction: int(a, 2).unwrap_or(0),
                    link: int(a, 3).unwrap_or(0),
                });
                vec![b(true)]
            }
            // SendConsistMessage(message, argument, direction) from a signal reaches the passing consist
            "SendConsistMessage" => {
                self.events.push(Event::ConsistMessage {
                    id: int(a, 0)?,
                    text: text(a, 1).unwrap_or_default(),
                    direction: int(a, 2).unwrap_or(0),
                });
                vec![]
            }
            "SetDebugDisplay" => {
                self.debug_display = flag(a, 0);
                vec![]
            }
            _ => return None,
        };
        Some(Ok(r))
    }

    fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
}

#[allow(dead_code)]
fn _n(a: &[Value]) -> Option<f32> {
    num(a, 0)
}
