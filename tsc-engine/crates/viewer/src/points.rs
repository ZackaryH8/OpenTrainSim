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

/// One blade, hinged at its heel.
pub struct Blade {
    pub model: Arc<GpuModel>,
    /// Where it is now.
    pub placed: Placement,
    points: Points,
    /// The way it closes for.
    exit: (Guid, End),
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
        exit: (Guid, End),
        swing: f32,
        graph: &TrackGraph,
    ) -> Self {
        let mut blade = Self {
            model,
            placed,
            points,
            exit,
            swing,
            open: 0.0,
        };
        blade.snap(graph);
        blade
    }

    fn wanted(&self, graph: &TrackGraph) -> f32 {
        let closed = graph.exit(self.points.toe) == Some(self.exit);
        f32::from(!closed)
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
