//! Runs the trains the computer drives (spec: `ai-traffic.md`, `dispatcher.md`).
//!
//! These trains are not simulated: each is moved along its way at the speed a careful driver would
//! have there. `calls` is what a train has to do, `course` its way as one line in metres,
//! `profile` how fast it can go, `holds` the track it keeps other trains off, and `train` how one
//! gets along. [`Dispatcher`] has them all and decides who goes first.

mod booking;
mod calls;
mod course;
mod dispatcher;
mod holds;
mod portal;
mod profile;
mod train;

pub use calls::{Call, Job, Place, Service, call, calls, loading_time, standing_time, starts_in};
pub use course::{LinkSpeed, SignalSpeed, Turn, turns};
pub use dispatcher::{Dispatcher, Journey, Player, Progress, Seen, Track};
pub use portal::{out_after, way_out};
pub use profile::{Hauled, Performance};
pub use train::{Boarding, Motion, State};

/// A stretch of a ribbon: metres from its start, the lower first.
pub type Stretch = (world::Guid, f32, f32);

/// Metres per second in a mile per hour.
const MPH: f32 = 0.447_04;
