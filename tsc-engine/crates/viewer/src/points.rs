//! What moves with the points: the switch blades, rails cut out of the track, and the levers.

use std::sync::Arc;

use glam::Mat3;
use render::{GpuModel, Placement};
use world::{End, Guid, TrackGraph};

/// The animation of a junction's lever that the points move (`AnimID` of the track rules).
pub const LEVER_ANIMATION: &str = "Switch";

/// For junctions where neither they nor their track rules give a time.
const DEFAULT_SECONDS: f32 = 1.0;

/// The points a blade belongs to.
#[derive(Debug, Clone, Copy)]
pub struct Points {
    /// The one way into them.
    pub toe: (Guid, End),
    /// Seconds to move over.
    pub seconds: f32,
}

impl Points {
    fn time(&self) -> f32 {
        if self.seconds > 0.0 {
            self.seconds
        } else {
            DEFAULT_SECONDS
        }
    }
}

/// Where the states of a kind of points put its lever, 0 to 1 along the animation (IDA: each
/// pattern's `vf34`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Throw {
    /// Straight on at the start, turned out at the end.
    Turnout,
    /// Straight on in the middle, left at the start, right at the end.
    ThreeWay,
    SingleSlip,
    DoubleSlip,
}

impl Throw {
    /// By the class of the junction's pattern. `None` for those with no lever to move.
    pub fn of(kind: &str) -> Option<Self> {
        match kind {
            "cTurnoutPattern" => Some(Self::Turnout),
            "c3WayPattern" => Some(Self::ThreeWay),
            "cSingleSlipPattern" => Some(Self::SingleSlip),
            "cDoubleSlipPattern" => Some(Self::DoubleSlip),
            _ => None,
        }
    }

    fn ratio(self, state: u8) -> f32 {
        match (self, state) {
            (Self::ThreeWay, 0) => 0.5,
            (Self::ThreeWay, 1) => 0.0,
            (Self::ThreeWay, _) => 1.0,
            (Self::DoubleSlip, state) => f32::from(state > 1),
            (_, state) => f32::from(state > 0),
        }
    }
}

/// The lever or motor standing at a junction.
#[derive(Debug, Clone, Copy)]
pub struct Lever {
    /// The scenery object that shows it.
    pub object: Guid,
    points: Points,
    throw: Throw,
    /// How far through its animation it is.
    ratio: f32,
}

impl Lever {
    pub fn new(object: Guid, points: Points, throw: Throw, graph: &TrackGraph) -> Self {
        let mut lever = Self {
            object,
            points,
            throw,
            ratio: throw.ratio(0),
        };
        lever.snap(graph);
        lever
    }

    pub fn ratio(&self) -> f32 {
        self.ratio
    }

    fn wanted(&self, graph: &TrackGraph) -> f32 {
        let state = graph.state_at(self.points.toe);
        state.map_or(self.ratio, |state| self.throw.ratio(state))
    }

    /// Puts it where the points are set, at once.
    pub fn snap(&mut self, graph: &TrackGraph) {
        self.ratio = self.wanted(graph);
    }

    /// Lets `seconds` pass in which it moves towards where the points are set. Returns whether
    /// it moved.
    pub fn advance(&mut self, graph: &TrackGraph, seconds: f32) -> bool {
        let wanted = self.wanted(graph);
        if self.ratio == wanted {
            return false;
        }
        // A three-way takes the whole time for each half of its animation.
        let way = if self.throw == Throw::ThreeWay {
            0.5
        } else {
            1.0
        };
        let step = way * seconds / self.points.time();
        self.ratio += (wanted - self.ratio).clamp(-step, step);
        true
    }
}

/// When a blade lies against its stock rail.
#[derive(Debug, Clone, Copy)]
pub enum Closes {
    /// While the points lead this way.
    For((Guid, End)),
    /// In every state of the points but these, a bit for each.
    Except(u8),
}

/// One blade, hinged at its heel.
pub struct Blade {
    pub model: Arc<GpuModel>,
    /// Where it is now.
    pub placed: Placement,
    points: Points,
    closes: Closes,
    /// Radians about its heel when fully open.
    swing: f32,
    /// How far open it is, 0 to 1.
    open: f32,
}

impl Blade {
    /// `placed` is where the blade is when closed. `graph` says which way the points are set.
    pub fn new(
        model: Arc<GpuModel>,
        placed: Placement,
        points: Points,
        closes: Closes,
        swing: f32,
        graph: &TrackGraph,
    ) -> Self {
        let mut blade = Self {
            model,
            placed,
            points,
            closes,
            swing,
            open: 0.0,
        };
        blade.snap(graph);
        blade
    }

    fn wanted(&self, graph: &TrackGraph) -> f32 {
        let toe = self.points.toe;
        let open = match self.closes {
            Closes::For(exit) => graph.exit(toe) != Some(exit),
            Closes::Except(states) => graph
                .state_at(toe)
                .and_then(|state| states.checked_shr(state.into()))
                .is_some_and(|rest| rest & 1 == 1),
        };
        f32::from(open)
    }

    /// Puts it where the points are set, at once.
    pub fn snap(&mut self, graph: &TrackGraph) {
        self.place(self.wanted(graph));
    }

    /// Lets `seconds` pass in which it moves towards where the points are set.
    pub fn advance(&mut self, graph: &TrackGraph, seconds: f32) {
        let wanted = self.wanted(graph);
        if self.open != wanted {
            let step = seconds / self.points.time();
            self.place(self.open + (wanted - self.open).clamp(-step, step));
        }
    }

    fn place(&mut self, open: f32) {
        self.open = open;
        self.placed.axes = Mat3::from_rotation_y(self.swing * open);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_state_has_its_place_on_the_lever() {
        let places = |throw: Throw, states: u8| (0..states).map(|s| throw.ratio(s)).collect();
        let turnout: Vec<f32> = places(Throw::Turnout, 2);
        assert_eq!(turnout, [0.0, 1.0]);
        let three: Vec<f32> = places(Throw::ThreeWay, 3);
        assert_eq!(three, [0.5, 0.0, 1.0]);
        let single: Vec<f32> = places(Throw::SingleSlip, 3);
        assert_eq!(single, [0.0, 1.0, 1.0]);
        let double: Vec<f32> = places(Throw::DoubleSlip, 4);
        assert_eq!(double, [0.0, 0.0, 1.0, 1.0]);
    }
}
