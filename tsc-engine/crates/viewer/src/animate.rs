//! What moves on a vehicle's model: its animations, and the nodes controls show and hide
//! (spec: `animation.md`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::drive::headlights::LampNodes;
use animation::{Exterior, NodePose};
use assets::{Animation, Library};
use controls::{ControlSet, Difficulty};
use glam::{Quat, Vec3};
use render::Nodes;
use script::VehicleObject;
use world::VehicleAnimations;

/// What changed on a vehicle's models since last time. A node that is not in a model is left out
/// there. The cab often names nodes as the vehicle's own model does (the Class 156's wipers), with
/// other places for them, so what moves one must not move the other.
#[derive(Debug, Default, PartialEq)]
pub struct Update {
    /// Of the vehicle's own model: exterior animations and the clips scripts move.
    pub poses: Vec<NodePose>,
    /// Of the cab: the animations of its levers, needles and so on.
    pub cab_poses: Vec<NodePose>,
    /// What scripts show and hide, on both.
    pub shown: Vec<(String, bool)>,
    /// What the cab's visibility objects show and hide.
    pub cab_shown: Vec<(String, bool)>,
    /// Of the vehicle's own model: its lamp nodes, all of them.
    pub lamps: Option<LampNodes>,
    /// Of the children with their own models.
    pub parts: Vec<PartUpdate>,
    /// Wheel nodes and how far each has turned about its X axis, radians.
    pub spins: Vec<(String, f32)>,
    /// Set when `ActivateEntity` has switched the vehicle off (true) or on again.
    pub off: Option<bool>,
}

impl Update {
    pub fn is_empty(&self) -> bool {
        self.off.is_none()
            && self.poses.is_empty()
            && self.cab_poses.is_empty()
            && self.shown.is_empty()
            && self.cab_shown.is_empty()
            && self.spins.is_empty()
            && self.lamps.is_none()
            && self.parts.is_empty()
    }
}

/// What changed on one child's model.
#[derive(Debug, Default, PartialEq)]
pub struct PartUpdate {
    /// The child's name in lower case.
    pub name: String,
    pub poses: Vec<NodePose>,
    pub shown: Vec<(String, bool)>,
    /// As [`Update::off`], for this child.
    pub off: Option<bool>,
}

struct Exteriors {
    control: String,
    clip: String,
    difficulty: Difficulty,
    state: Exterior,
    seen: Option<f32>,
}

struct CabClip {
    control: String,
    animation: Arc<Animation>,
    difficulty: Difficulty,
    seen: Option<f32>,
}

struct Visibility {
    def: world::VisibilityObject,
    seen: Option<bool>,
}

/// One vehicle's animations and the controls that run them.
pub struct Animator {
    exterior: Vec<Exteriors>,
    cab: Vec<CabClip>,
    visibility: Vec<Visibility>,
    nodes: HashMap<String, bool>,
    /// As `nodes`, for each child with its own model, by child and then node.
    part_nodes: HashMap<String, HashMap<String, bool>>,
    /// Whether the vehicle is drawn as switched off, and which children are.
    off: bool,
    parts_off: HashSet<String>,
    /// Wheel nodes with their radius in metres.
    wheels: Vec<(String, f32)>,
    references: Vec<world::ControlReference>,
    /// Metres the vehicle has run, kept below one turn of the largest wheel's worth by wrapping
    /// each wheel's angle instead.
    run: f64,
}

impl Animator {
    /// Reads the vehicle's animation files into `object`'s clips.
    pub fn new(
        library: &Library,
        list: &VehicleAnimations,
        wheels: Vec<(String, f32)>,
        object: &mut VehicleObject,
    ) -> Self {
        let read = |path: &str| match library.read_animation(path)? {
            Ok(animation) => Some(Arc::new(animation)),
            Err(error) => {
                eprintln!("animation {path}: {error}");
                None
            }
        };
        for named in &list.named {
            if let Some(animation) = read(&named.path) {
                object.clips.add(&named.id, animation);
            }
        }
        let exterior = list
            .exterior
            .iter()
            .filter_map(|def| {
                let length = object.clips.length(&def.animation)?;
                Some(Exteriors {
                    control: def.control.clone(),
                    clip: def.animation.clone(),
                    difficulty: def.difficulty,
                    state: Exterior::new(def.style, length),
                    seen: None,
                })
            })
            .collect();
        let mut loaded: HashMap<&str, Option<Arc<Animation>>> = HashMap::new();
        let cab = list
            .cab
            .iter()
            .filter_map(|def| {
                let animation = loaded
                    .entry(def.path.as_str())
                    .or_insert_with(|| read(&def.path))
                    .clone()?;
                Some(CabClip {
                    control: def.control.clone(),
                    animation,
                    difficulty: def.difficulty,
                    seen: None,
                })
            })
            .collect();
        Self {
            exterior,
            cab,
            visibility: list
                .visibility
                .iter()
                .map(|def| Visibility {
                    def: def.clone(),
                    seen: None,
                })
                .collect(),
            nodes: HashMap::new(),
            part_nodes: HashMap::new(),
            off: false,
            parts_off: HashSet::new(),
            wheels,
            references: list.references.clone(),
            run: 0.0,
        }
    }

    /// Moves everything on by `seconds` for a player at `level`. `moved` is how far the consist
    /// ran; a `flipped` vehicle faces the other way, so its wheels turn the other way for it.
    pub fn step(
        &mut self,
        seconds: f32,
        moved: f64,
        flipped: bool,
        level: Difficulty,
        object: &mut VehicleObject,
    ) -> Update {
        let mut update = Update::default();
        if moved != 0.0 {
            self.run += if flipped { -moved } else { moved };
            update.spins = self
                .wheels
                .iter()
                .map(|(node, radius)| {
                    let turns = self.run / (std::f64::consts::TAU * f64::from(*radius));
                    (node.clone(), (turns.fract() * std::f64::consts::TAU) as f32)
                })
                .collect();
        }
        for reference in &self.references {
            let Some(value) = object.controls.value(&reference.control) else {
                continue;
            };
            let out = reference_output(reference, value);
            if object.controls.value(&reference.reference) != Some(out) {
                object.controls.apply(&reference.reference, out);
            }
        }
        let controls = &object.controls;
        for slot in &mut self.exterior {
            let Some(value) = controls.value(&slot.control) else {
                continue;
            };
            let first = slot.seen.is_none();
            let changed = slot.seen.is_some_and(|seen| seen != value);
            slot.seen = Some(value);
            if first {
                let at = slot.state.rest_for(value);
                object.clips.set_wrapped(&slot.clip, at);
            } else if changed
                && slot.difficulty.usable_at(level)
                && let Some(at) = slot.state.value_changed(value)
            {
                object.clips.set_wrapped(&slot.clip, at);
            }
            if let Some(at) = slot.state.step(seconds, value) {
                object.clips.set_wrapped(&slot.clip, at);
            }
        }
        for slot in &mut self.cab {
            let Some(value) = controls.value(&slot.control) else {
                continue;
            };
            if slot.seen == Some(value) || !slot.difficulty.usable_at(level) {
                continue;
            }
            slot.seen = Some(value);
            let ratio = position(controls, &slot.control, value);
            let time = slot.animation.duration * ratio;
            update
                .cab_poses
                .extend(slot.animation.sample(time).map(|pose| NodePose {
                    node: pose.node.to_owned(),
                    translation: pose.translation,
                    rotation: pose.rotation,
                    mirrored: pose.mirrored,
                }));
        }
        for slot in &mut self.visibility {
            if !slot.def.difficulty.usable_at(level) {
                continue;
            }
            let value = if slot.def.by_target {
                controls.target(&slot.def.control)
            } else {
                controls.value(&slot.def.control)
            };
            let Some(value) = value else { continue };
            let shown = slot.def.lower <= value && value <= slot.def.upper;
            if slot.seen != Some(shown) {
                slot.seen = Some(shown);
                update.cab_shown.push((slot.def.node.clone(), shown));
            }
        }
        for (node, shown) in &object.nodes {
            if self.nodes.get(node) != Some(shown) {
                self.nodes.insert(node.clone(), *shown);
                update.shown.push((node.clone(), *shown));
            }
        }
        let turned = self.off != object.inactive;
        if turned {
            self.off = object.inactive;
            update.off = Some(self.off);
        }
        for (name, part) in &mut object.parts {
            let mut changed = PartUpdate::default();
            for (node, shown) in &part.nodes {
                let known = self.part_nodes.get(name).and_then(|nodes| nodes.get(node));
                if known != Some(shown) {
                    let known = self.part_nodes.entry(name.clone()).or_default();
                    known.insert(node.clone(), *shown);
                    changed.shown.push((node.clone(), *shown));
                }
            }
            let off = part.inactive;
            let was_off = self.parts_off.contains(name);
            if off != was_off || turned {
                changed.off = Some(off);
                if off {
                    self.parts_off.insert(name.clone());
                } else {
                    self.parts_off.remove(name);
                }
            }
            part.clips.advance(seconds);
            changed.poses.extend(part.clips.apply());
            if !changed.poses.is_empty() || !changed.shown.is_empty() || changed.off.is_some() {
                changed.name.clone_from(name);
                update.parts.push(changed);
            }
        }
        object.clips.advance(seconds);
        update.poses.extend(object.clips.apply());
        update
    }
}

/// What a multi-reference lever sets its other control to: the matching point between the two
/// outputs, held at the nearer one outside the lever's range.
fn reference_output(reference: &world::ControlReference, value: f32) -> f32 {
    let span = reference.maximum - reference.minimum;
    let ratio = if span > 0.0 {
        ((value - reference.minimum) / span).clamp(0.0, 1.0)
    } else {
        1.0
    };
    reference.output_at_min + (reference.output_at_max - reference.output_at_min) * ratio
}

/// How far a control is from its minimum to its maximum, 0 to 1 (1 if it has no range).
fn position(controls: &ControlSet, name: &str, value: f32) -> f32 {
    let (Some(min), Some(max)) = (controls.minimum(name), controls.maximum(name)) else {
        return 1.0;
    };
    if max > min {
        ((value - min) / (max - min)).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// Puts an update on a copy of the vehicle's own model, whose nodes are in `pose`.
pub fn apply(model: &Nodes, pose: &mut render::NodePose, update: &Update) {
    move_to(model, pose, &update.poses);
    for (node, angle) in &update.spins {
        model.spin_node(pose, node, *angle);
    }
    show(model, pose, &update.shown);
    if let Some(lamps) = &update.lamps {
        model.show_matching(pose, |name| lamps.shows(name));
    }
    switch(pose, update.off);
    model.solve(pose);
}

/// As [`apply`], for a copy of the vehicle's cab.
pub fn apply_cab(model: &Nodes, pose: &mut render::NodePose, update: &Update) {
    move_to(model, pose, &update.cab_poses);
    show(model, pose, &update.cab_shown);
    show(model, pose, &update.shown);
    switch(pose, update.off);
    model.solve(pose);
}

/// As [`apply`], for a child of the driven vehicle that is seen from the cab. The cab's
/// visibility objects may name its nodes too.
pub fn apply_part(model: &Nodes, pose: &mut render::NodePose, name: &str, update: &Update) {
    show(model, pose, &update.cab_shown);
    apply_child(model, pose, name, update);
}

/// As [`apply`], for a child of a vehicle that is seen from outside (the AP Class 365's `lights`).
pub fn apply_child(model: &Nodes, pose: &mut render::NodePose, name: &str, update: &Update) {
    switch(pose, update.off);
    for part in update
        .parts
        .iter()
        .filter(|part| part.name.eq_ignore_ascii_case(name))
    {
        move_to(model, pose, &part.poses);
        show(model, pose, &part.shown);
        switch(pose, part.off);
    }
    model.solve(pose);
}

fn switch(pose: &mut render::NodePose, off: Option<bool>) {
    if let Some(off) = off {
        pose.set_off(off);
    }
}

fn move_to(model: &Nodes, pose: &mut render::NodePose, changes: &[NodePose]) {
    for change in changes {
        let scale = Vec3::splat(if change.mirrored { -1.0 } else { 1.0 });
        model.pose_node(
            pose,
            &change.node,
            change.translation.map(Vec3::from),
            change.rotation.map(Quat::from_array),
            Some(scale),
        );
    }
}

fn show(model: &Nodes, pose: &mut render::NodePose, shown: &[(String, bool)]) {
    for (node, shown) in shown {
        model.show_node(pose, node, *shown);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_multi_reference_lever_maps_its_range() {
        let reference = world::ControlReference {
            control: "L".into(),
            reference: "R".into(),
            minimum: 0.5,
            maximum: 1.0,
            output_at_min: 0.0,
            output_at_max: 10.0,
        };
        assert_eq!(reference_output(&reference, 0.0), 0.0);
        assert_eq!(reference_output(&reference, 0.75), 5.0);
        assert_eq!(reference_output(&reference, 2.0), 10.0);
    }

    fn one_wheel() -> (Animator, VehicleObject) {
        let animator = Animator {
            exterior: Vec::new(),
            cab: Vec::new(),
            visibility: Vec::new(),
            nodes: HashMap::new(),
            part_nodes: HashMap::new(),
            off: false,
            parts_off: HashSet::new(),
            wheels: vec![("wheel".to_owned(), 0.5)],
            references: Vec::new(),
            run: 0.0,
        };
        (animator, VehicleObject::new(ControlSet::new(Vec::new())))
    }

    #[test]
    fn a_flipped_vehicles_wheels_turn_the_other_way() {
        // One metre on a 0.5 m wheel is 2 radians of turn for a car facing the way the train runs.
        let (mut facing, mut object) = one_wheel();
        let forwards = facing.step(0.1, 1.0, false, Difficulty::Expert, &mut object);
        assert!(
            (forwards.spins[0].1 - 2.0).abs() < 1e-4,
            "{:?}",
            forwards.spins
        );

        let (mut turned, mut object) = one_wheel();
        let backwards = turned.step(0.1, 1.0, true, Difficulty::Expert, &mut object);
        assert!(
            (backwards.spins[0].1 + 2.0).abs() < 1e-4,
            "{:?}",
            backwards.spins
        );
    }

    #[test]
    fn turning_a_vehicle_round_mid_run_does_not_jump_its_wheels() {
        let (mut animator, mut object) = one_wheel();
        let before = animator.step(0.1, 1.0, false, Difficulty::Expert, &mut object);
        // Turned round, the same wheel runs back over the same metre to where it started.
        let after = animator.step(0.1, 1.0, true, Difficulty::Expert, &mut object);
        assert!((before.spins[0].1 - 2.0).abs() < 1e-4, "{:?}", before.spins);
        assert!(after.spins[0].1.abs() < 1e-4, "{:?}", after.spins);
    }
}
