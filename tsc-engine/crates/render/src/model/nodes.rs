//! The nodes of a model: what moves and hides, for each copy apart. None of it is on the GPU, so
//! copies can be posed while the model itself is not loaded.

use assets::Model;
use glam::{Mat4, Quat, Vec3};

#[derive(Clone)]
struct Node {
    name: String,
    /// From the node to the model.
    to_model: Mat4,
    /// From the node to its parent, as the model file has it.
    rest: Mat4,
    parent: Option<usize>,
    visible: bool,
    /// `Some(true)` for a node (or a child of one) that only shows at night, `Some(false)` for
    /// one that only shows by day.
    only_at_night: Option<bool>,
}

/// Where the nodes of one copy of a model are. Copies that are not posed use the model's own.
#[derive(Debug, Clone, PartialEq)]
pub struct NodePose {
    /// From the node to its parent.
    local: Vec<Mat4>,
    visible: Vec<bool>,
    /// From the node to the model.
    to_model: Vec<Mat4>,
    /// Nothing of this copy is drawn; what its nodes show is kept for when it is again.
    off: bool,
    /// How much of the copy shows, 0 to 1: below 1 it is blended over what is behind it.
    opacity: f32,
}

impl NodePose {
    pub fn set_off(&mut self, off: bool) {
        self.off = off;
    }

    /// Fades the whole copy: 1 is solid, and at 0 it is not drawn.
    pub fn set_opacity(&mut self, opacity: f32) {
        self.opacity = opacity.clamp(0.0, 1.0);
    }

    /// See [`set_opacity`](Self::set_opacity).
    pub fn opacity(&self) -> f32 {
        self.opacity
    }
}

/// The nodes of a model, as its file has them.
#[derive(Clone)]
pub struct Nodes(Vec<Node>);

impl Nodes {
    /// The nodes of a model file.
    pub fn new(model: &Model) -> Self {
        let mut nodes: Vec<Node> = model
            .transforms
            .iter()
            .map(|transform| {
                let mut to_model = Mat4::from_cols_array(&transform.local);
                let mut parent = transform.parent;
                while let Some(index) = parent {
                    let above = &model.transforms[index];
                    to_model = Mat4::from_cols_array(&above.local) * to_model;
                    parent = above.parent;
                }
                Node {
                    name: transform.name.clone(),
                    to_model,
                    rest: Mat4::from_cols_array(&transform.local),
                    parent: transform.parent,
                    visible: true,
                    only_at_night: None,
                }
            })
            .collect();
        // Like the original, only the last node of each kind is switched with the time of day.
        let last = |matches: fn(&str) -> bool| nodes.iter().rposition(|n| matches(&n.name));
        let (night, day) = (last(is_night_name), last(is_day_name));
        for index in 0..nodes.len() {
            let mut node = Some(index);
            while let Some(at) = node {
                if Some(at) == night {
                    nodes[index].only_at_night = Some(true);
                } else if Some(at) == day {
                    nodes[index].only_at_night = Some(false);
                }
                node = nodes[at].parent;
            }
        }
        Self(nodes)
    }

    /// Shows or hides a node and everything below it. Returns whether there is such a node.
    pub fn set_visible(&mut self, name: &str, visible: bool) -> bool {
        let mut found = false;
        for node in self
            .0
            .iter_mut()
            .filter(|n| n.name.eq_ignore_ascii_case(name))
        {
            node.visible = visible;
            found = true;
        }
        found
    }

    /// Where every node is and which show, for a copy of this model: the model's own, until
    /// [`pose_node`](Self::pose_node) and [`show_node`](Self::show_node) change it.
    pub fn rest_pose(&self) -> NodePose {
        NodePose {
            local: self.0.iter().map(|n| n.rest).collect(),
            visible: self.0.iter().map(|n| n.visible).collect(),
            to_model: self.0.iter().map(|n| n.to_model).collect(),
            off: false,
            opacity: 1.0,
        }
    }

    /// Moves the nodes called `name` in `pose`, as animations do: where `translation` or
    /// `rotation` is given it replaces the one the model file has. `scale` replaces the scale.
    /// Returns whether there is such a node. Call [`solve`](Self::solve) once all are set.
    pub fn pose_node(
        &self,
        pose: &mut NodePose,
        name: &str,
        translation: Option<Vec3>,
        rotation: Option<Quat>,
        scale: Option<Vec3>,
    ) -> bool {
        let mut found = false;
        for (index, node) in self.matching(name) {
            let (rest_scale, turn, shift) = node.rest.to_scale_rotation_translation();
            pose.local[index] = Mat4::from_scale_rotation_translation(
                scale.unwrap_or(rest_scale),
                rotation.unwrap_or(turn),
                translation.unwrap_or(shift),
            );
            found = true;
        }
        found
    }

    /// Turns the nodes called `name` by `angle` radians about their own X axis from where the
    /// model has them at rest: a wheel's spin.
    pub fn spin_node(&self, pose: &mut NodePose, name: &str, angle: f32) -> bool {
        let mut found = false;
        for (index, node) in self.matching(name) {
            let (scale, turn, shift) = node.rest.to_scale_rotation_translation();
            pose.local[index] = Mat4::from_scale_rotation_translation(
                scale,
                turn * Quat::from_rotation_x(angle),
                shift,
            );
            found = true;
        }
        found
    }

    /// Shows or hides the nodes called `name` in `pose`. Only their own meshes: the game keeps a
    /// flag for each node and hides nothing below it (the AP Class 365's unlit DRA button is a
    /// child of the lit one).
    pub fn show_node(&self, pose: &mut NodePose, name: &str, visible: bool) -> bool {
        let mut found = false;
        for (index, _) in self.matching(name) {
            pose.visible[index] = visible;
            found = true;
        }
        found
    }

    /// Shows or hides the nodes that `shown` has an answer for, by their names.
    pub fn show_matching(&self, pose: &mut NodePose, shown: impl Fn(&str) -> Option<bool>) {
        for (node, visible) in self.0.iter().zip(&mut pose.visible) {
            if let Some(shown) = shown(&node.name) {
                *visible = shown;
            }
        }
    }

    /// Shows or hides every node of `pose`.
    pub fn show_all(&self, pose: &mut NodePose, visible: bool) {
        pose.visible.fill(visible);
    }

    /// Works out where each node of `pose` is after the changes.
    pub fn solve(&self, pose: &mut NodePose) {
        for index in 0..self.0.len() {
            let mut to_model = pose.local[index];
            let mut parent = self.0[index].parent;
            while let Some(above) = parent {
                to_model = pose.local[above] * to_model;
                parent = self.0[above].parent;
            }
            pose.to_model[index] = to_model;
        }
    }

    /// The first node with this name.
    pub fn find_node(&self, name: &str) -> Option<usize> {
        self.matching(name).next().map(|(index, _)| index)
    }

    /// The first node whose name starts with `prefix`, ignoring case.
    fn find_node_starting(&self, prefix: &str) -> Option<usize> {
        self.0.iter().position(|node| {
            let start = node.name.as_bytes().get(..prefix.len());
            start.is_some_and(|start| start.eq_ignore_ascii_case(prefix.as_bytes()))
        })
    }

    /// The node a `ParentNodeName` means: on an `animated` model the first whose name starts so,
    /// on a plain one the one of that name (spec: `lua-api/getNearPosition.md`).
    pub fn find_parent(&self, name: &str, animated: bool) -> Option<usize> {
        match animated {
            true => self.find_node_starting(name),
            false => self.find_node(name),
        }
    }

    /// Whether the model has a node with this name.
    pub fn has_node(&self, name: &str) -> bool {
        self.matching(name).next().is_some()
    }

    /// The size of the model's own node list, which a pose must match.
    pub fn node_count(&self) -> usize {
        self.0.len()
    }

    fn matching<'a>(&'a self, name: &'a str) -> impl Iterator<Item = (usize, &'a Node)> {
        self.0
            .iter()
            .enumerate()
            .filter(move |(_, n)| n.name.eq_ignore_ascii_case(name))
    }

    /// Whether `pose` has the node shown, by day or by night.
    pub fn shows_node(&self, node: Option<usize>, pose: Option<&NodePose>) -> bool {
        self.is_visible(node, pose, false) || self.is_visible(node, pose, true)
    }

    pub(super) fn is_visible(
        &self,
        node: Option<usize>,
        pose: Option<&NodePose>,
        night: bool,
    ) -> bool {
        node.is_none_or(|index| {
            pose.map_or(self.0[index].visible, |pose| {
                !pose.off && pose.opacity > 0.0 && pose.visible[index]
            }) && self.0[index].only_at_night.is_none_or(|only| only == night)
        })
    }

    /// From the node to the model; for no node, the model itself.
    pub fn node_matrix(&self, node: Option<usize>, pose: Option<&NodePose>) -> Mat4 {
        node.map_or(Mat4::IDENTITY, |node| {
            pose.map_or(self.0[node].to_model, |pose| pose.to_model[node])
        })
    }
}

/// Whether a node is for the night: its name ends in `_night` or has `night` in it.
fn is_night_name(name: &str) -> bool {
    name.to_ascii_lowercase().contains("night")
}

/// Whether a node is for the day: its name ends in `_day`.
fn is_day_name(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with("_day")
}

#[cfg(test)]
mod tests {
    #[test]
    fn day_and_night_names() {
        assert!(super::is_night_name("Lamp_Night"));
        assert!(super::is_night_name("nightglow"));
        assert!(super::is_day_name("Windows_day"));
        assert!(!super::is_day_name("day_windows"));
    }
}
