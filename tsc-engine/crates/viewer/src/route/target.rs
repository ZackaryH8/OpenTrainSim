//! The target the player is told about: the current one or the one picked in the task list, where
//! it is and how far the train has to go to it.

use super::*;
use crate::target_sign::{Icon, TargetSign};
use world::{Cargo, InstructionKind, Target};

/// A stretch of a ribbon that a marker names.
type Stretch = (Guid, f32, f32);

impl Task {
    /// The target picked in the task list as long as it is still to do, or else the next one.
    pub(super) fn marked(&self) -> Option<(usize, usize)> {
        let picked = self.picked.filter(|&at| self.timetable.is_pending(at));
        picked.or_else(|| self.timetable.next())
    }
}

/// The stretch that stands for a whole marker, the same one every time.
fn main_stretch(marker: &[Stretch]) -> Option<&Stretch> {
    let order = |stretch: &&Stretch| (stretch.0, stretch.1.to_bits());
    marker.iter().min_by_key(order)
}

/// How many calls there are to make from `target` on, as the guide has them.
pub(super) fn calls_from(task: &Task, target: &Target) -> Option<usize> {
    // The calls the guide goes by are those at markers the route has.
    let left = task.timetable.places_left().map(|(_, target)| target);
    let left = left.filter(|target| task.markers.contains_key(&target.entity));
    let left: Vec<_> = left.collect();
    let call = left.iter().position(|one| std::ptr::eq(*one, target))?;
    Some(left.len() - call)
}

impl RouteView {
    /// The sign over the target the player is told about.
    pub fn target_sign(&self) -> Option<TargetSign> {
        let (task, train) = (self.task.as_ref()?, self.train.as_ref()?);
        let marked = task.marked()?;
        let (kind, target) = task.timetable.target(marked)?;
        let marker = task.markers.get(&target.entity)?;
        let own = task.stands.get(&target.entity).copied();
        Some(TargetSign {
            at: own.or_else(|| train.place_of(main_stretch(marker)?))?,
            icon: self.icon_of(kind, target),
            name: target.name.clone(),
            metres: train.way_left(task, target)?,
            metric: train.metric.unwrap_or_default(),
        })
    }

    pub(super) fn icon_of(&self, kind: InstructionKind, target: &Target) -> Icon {
        match kind {
            InstructionKind::PickUpPassengers => Icon::Passengers,
            InstructionKind::PickUpFuelOrFreight => match self.cargo_at(&target.entity) {
                Some(Cargo::Coal | Cargo::Diesel | Cargo::Water) => Icon::Fuel,
                Some(Cargo::Container | Cargo::Bulk) => Icon::Freight,
                None => Icon::Stop,
            },
            InstructionKind::ConsistOperations => Icon::Couple,
            InstructionKind::StopAt if target.min_speed > 0 => Icon::Pass,
            InstructionKind::StopAt | InstructionKind::Trigger { .. } => Icon::Stop,
        }
    }
}

impl Train {
    /// How far the train has to go to `target`, metres: along its way there, or else as the
    /// points are set, or else straight. 0 once it is on the target's marker.
    pub(super) fn way_left(&self, task: &Task, target: &Target) -> Option<f32> {
        let marker = task.markers.get(&target.entity)?;
        if self.is_on(marker) {
            return Some(0.0);
        }
        self.along_way(task, target, marker)
            .or_else(|| self.distance_to(marker))
            .or_else(|| {
                let place = self.place_of(main_stretch(marker)?)?;
                let front = self.stock.follower;
                let front = self.place_of(&(front.ribbon, front.at, front.at))?;
                Some(front.distance(place) as f32)
            })
    }

    fn along_way(&self, task: &Task, target: &Target, marker: &[Stretch]) -> Option<f32> {
        let ends = [true, false].map(|front| self.stock.end(self.rails(), front));
        let left = calls_from(task, target)?;
        self.guide.metres_to(&self.graph, ends, left, marker)
    }

    /// Where a stretch of a ribbon starts.
    fn place_of(&self, &(ribbon, from, _): &Stretch) -> Option<DVec3> {
        let (curves, heights) = self.shapes.get(&ribbon)?;
        let point = world::point_at(curves, heights, from)?;
        Some(DVec3::from(point.position))
    }
}
