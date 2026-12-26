//! Switch blades: rails cut out of the track so that they can move with the points.

use std::sync::Arc;

use glam::Mat3;
use render::{GpuModel, Placement};
use world::{End, Guid, TrackGraph};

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
            let time = if self.points.seconds > 0.0 {
                self.points.seconds
            } else {
                DEFAULT_SECONDS
            };
            let step = seconds / time;
            self.place(self.open + (wanted - self.open).clamp(-step, step));
        }
    }

    fn place(&mut self, open: f32) {
        self.open = open;
        self.placed.axes = Mat3::from_rotation_y(self.swing * open);
    }
}
