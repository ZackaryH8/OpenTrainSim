//! What a vehicle's blueprint holds: the objects its scripts call, and the models seen from inside.

use glam::Mat4;
use render::{NodePose, Nodes};
use script::{Child, ChildKind, LightDefaults};

use super::*;

/// What a vehicle holds, for its scripts to call.
pub(super) struct Children {
    list: Rc<[Child]>,
    /// The animations of those that have any, by the child's place in the list.
    animations: Vec<(usize, String, Arc<assets::Animation>)>,
    /// Those that go along with a node of the vehicle's own model.
    on_nodes: Vec<OnNode>,
}

/// A child on a node of the vehicle's model, or inside one that is.
#[derive(Clone)]
struct OnNode {
    child: usize,
    node: String,
    /// The vehicle's model is an animated one.
    animated: bool,
    /// From the child to the node.
    from_node: Mat4,
}

impl Children {
    /// Tells a vehicle where its children on nodes are, with the nodes as `pose` has them.
    pub fn follow(&self, object: &mut VehicleObject, nodes: &Nodes, pose: &NodePose) {
        for on in &self.on_nodes {
            if let Some(node) = find(nodes, &on.node, on.animated) {
                let matrix = nodes.node_matrix(Some(node), Some(pose)) * on.from_node;
                let place = matrix.w_axis.truncate().into();
                object.moved_places.insert(on.child, place);
            }
        }
    }

    /// Tells a vehicle of this kind what it holds. Each child that has a model has its own nodes
    /// and animations: the game gives each its own renderer (`cSceneryRender::Lua_ActivateNode`
    /// works on the one `Call("child:...")` reaches).
    pub fn give(&self, object: &mut VehicleObject) {
        object.children = Some(self.list.clone());
        let models = self
            .list
            .iter()
            .filter(|child| child.kind == ChildKind::Model);
        for child in models {
            let key = script::child_key(Some(&self.list), &child.path, &child.name);
            object.parts.entry(key.to_ascii_lowercase()).or_default();
        }
        for (child, name, animation) in &self.animations {
            let child = &self.list[*child];
            let key = script::child_key(Some(&self.list), &child.path, &child.name);
            let part = key.to_ascii_lowercase();
            let part = object.parts.entry(part).or_default();
            part.clips.add(name, animation.clone());
        }
    }
}

/// The colour and range a light's blueprint gives it.
fn light_defaults(light: &world::LightSpec) -> LightDefaults {
    LightDefaults {
        colour: light.colour,
        range: light.radius,
    }
}

/// From a child to the object that holds it. A child with a `ParentNodeName` that the parent's
/// model has stands on that node: on an animated model the first whose name starts so, on a plain
/// one the one of that name, ignoring case either way (spec: `lua-api/getNearPosition.md`).
fn in_parent(
    matrix: Mat4,
    parent_node: Option<&str>,
    nodes: Option<&Nodes>,
    animated: bool,
) -> Mat4 {
    let on_node = parent_node.zip(nodes).and_then(|(name, nodes)| {
        let node = find(nodes, name, animated)?;
        Some(nodes.node_matrix(Some(node), None) * matrix)
    });
    on_node.unwrap_or(matrix)
}

/// The node a `ParentNodeName` means.
fn find(nodes: &Nodes, name: &str, animated: bool) -> Option<usize> {
    match animated {
        true => nodes.find_node_starting(name),
        false => nodes.find_node(name),
    }
}

/// Reads what a vehicle's blueprint holds, to any depth. `None` if it cannot be read.
pub(super) fn children_of(library: &Library, path: &Path) -> Option<Children> {
    struct Found<'a> {
        library: &'a Library,
        list: Vec<Child>,
        animations: Vec<(usize, String, Arc<assets::Animation>)>,
        /// The blueprints it is in at the moment.
        above: Vec<world::BlueprintId>,
        /// Where in each of their children it is.
        path: Vec<usize>,
        on_nodes: Vec<OnNode>,
    }

    impl Found<'_> {
        /// `carried` is the node of the vehicle's model that `object` goes along with: its name,
        /// and the inverse of where it is at rest.
        fn add(
            &mut self,
            object: world::ObjectBlueprint,
            to_vehicle: Mat4,
            carried: Option<(&str, bool, Mat4)>,
        ) {
            let on_nodes = object.children.iter().any(|c| c.parent_node.is_some());
            let nodes = on_nodes.then(|| self.nodes(&object)).flatten();
            for (index, child) in object.children.into_iter().enumerate() {
                let id = &child.blueprint;
                // The game makes no child of a blueprint it cannot find, nor of one that the
                // child would be inside (IDA `cEntityContainer::vf8` 0x1806f2d00).
                if self.above.contains(id) {
                    continue;
                }
                let bytes = self
                    .library
                    .read_blueprint(&id.provider, &id.product, &id.path);
                let Some(inner) =
                    bytes.and_then(|bytes| world::ObjectBlueprint::read(&bytes.ok()?).ok())
                else {
                    continue;
                };
                let matrix = to_vehicle
                    * in_parent(
                        Mat4::from_cols_array(&child.matrix),
                        child.parent_node.as_deref(),
                        nodes.as_ref(),
                        object.animated_model,
                    );
                let kind = match inner.class.as_str() {
                    "cSoundBlueprint" => ChildKind::Sound,
                    "cEmitterBlueprint" => ChildKind::Emitter,
                    _ if inner.light.is_some() => ChildKind::Light,
                    _ => ChildKind::Model,
                };
                for (name, path) in &inner.named_animations {
                    match self.library.read_animation(path) {
                        Some(Ok(animation)) => {
                            let animation = (self.list.len(), name.clone(), Arc::new(animation));
                            self.animations.push(animation);
                        }
                        Some(Err(error)) => eprintln!("animation {path}: {error}"),
                        None => eprintln!("animation {path}: not found"),
                    }
                }
                // Only the vehicle's own nodes are followed; a child's are taken at rest.
                let own = child
                    .parent_node
                    .as_deref()
                    .filter(|_| self.above.is_empty());
                let own = own.zip(nodes.as_ref()).and_then(|(name, nodes)| {
                    let node = find(nodes, name, object.animated_model)?;
                    let rest = nodes.node_matrix(Some(node), None);
                    Some((name, object.animated_model, rest.inverse()))
                });
                let carried = own.or(carried);
                if let Some((node, animated, to_node)) = carried {
                    self.on_nodes.push(OnNode {
                        child: self.list.len(),
                        node: node.to_owned(),
                        animated,
                        from_node: to_node * matrix,
                    });
                }
                self.path.push(index);
                self.list.push(Child {
                    name: child.name,
                    kind,
                    depth: self.above.len(),
                    path: self.path.clone(),
                    place: matrix.w_axis.truncate().into(),
                    light: inner.light.as_ref().map(light_defaults),
                });
                self.above.push(child.blueprint);
                self.add(inner, matrix, carried);
                self.above.pop();
                self.path.pop();
            }
        }

        /// The nodes of an object's model, at rest.
        fn nodes(&self, object: &world::ObjectBlueprint) -> Option<Nodes> {
            let (path, _) = self.library.find_model(object.geometry.as_deref()?)?;
            match crate::loader::read_model(&path) {
                Ok(model) => Some(Nodes::new(&model)),
                Err(error) => {
                    eprintln!("{error}");
                    None
                }
            }
        }
    }

    let object = world::ObjectBlueprint::read(&assets::read_file(path).ok()?).ok()?;
    let mut found = Found {
        library,
        list: Vec::new(),
        animations: Vec::new(),
        above: Vec::new(),
        path: Vec::new(),
        on_nodes: Vec::new(),
    };
    found.add(object, Mat4::IDENTITY, None);
    Some(Children {
        list: found.list.into(),
        animations: found.animations,
        on_nodes: found.on_nodes,
    })
}

/// The children of a vehicle's blueprint that have a model seen only from inside: each with
/// its place among the vehicle's children and its blueprint file.
pub(crate) fn cab_children(
    library: &Library,
    blueprint: &[u8],
) -> Vec<(usize, world::Child, Vec<u8>, world::ObjectBlueprint)> {
    let Ok(vehicle) = world::ObjectBlueprint::read(blueprint) else {
        return Vec::new();
    };
    let children = vehicle.children.into_iter().enumerate();
    children
        .filter_map(|(index, child)| {
            let id = &child.blueprint;
            let bytes = library
                .read_blueprint(&id.provider, &id.product, &id.path)?
                .ok()?;
            let part = world::ObjectBlueprint::read(&bytes).ok()?;
            let seen = part.internal_view && !part.is_editor_only() && part.geometry.is_some();
            seen.then_some((index, child, bytes, part))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::LightShape;

    #[test]
    fn a_light_gives_the_colour_and_range_of_its_blueprint() {
        let spec = world::LightSpec {
            shape: LightShape::Point,
            radius: 40.0,
            colour: [0.5, 0.25, 0.0],
            day_night: false,
            projected_texture: None,
            anim_texture: None,
            flare: None,
        };
        assert_eq!(
            light_defaults(&spec),
            LightDefaults {
                colour: [0.5, 0.25, 0.0],
                range: 40.0,
            }
        );
    }

    #[test]
    fn a_child_stands_on_the_node_its_parent_model_has() {
        let node = |name: &str, x: f32| assets::Transform {
            name: name.into(),
            parent: None,
            local: Mat4::from_translation(glam::Vec3::new(x, 0.0, 0.0)).to_cols_array(),
        };
        let nodes = Nodes::new(&assets::Model {
            materials: Vec::new(),
            transforms: vec![node("Panto_3_arm", 4.0), node("panto_3", 7.0)],
            vertex_buffers: Vec::new(),
            indices: Vec::new(),
            draws: Vec::new(),
            min: [0.0; 3],
            max: [0.0; 3],
        });
        let own = Mat4::from_translation(glam::Vec3::new(0.0, 1.0, 0.0));
        let x = |name, animated| {
            let placed = in_parent(own, name, Some(&nodes), animated);
            placed.w_axis.truncate().to_array()
        };
        // An animated model takes the first node that starts with the name.
        assert_eq!(x(Some("PANTO_3"), true), [4.0, 1.0, 0.0]);
        assert_eq!(x(Some("PANTO_3"), false), [7.0, 1.0, 0.0]);
        assert_eq!(x(Some("panto"), false), [0.0, 1.0, 0.0]);
        assert_eq!(x(None, true), [0.0, 1.0, 0.0]);
    }

    fn nodes(named: &[(&str, f32)]) -> Nodes {
        let transforms = named.iter().map(|&(name, x)| assets::Transform {
            name: name.into(),
            parent: None,
            local: Mat4::from_translation(glam::Vec3::new(x, 0.0, 0.0)).to_cols_array(),
        });
        Nodes::new(&assets::Model {
            materials: Vec::new(),
            transforms: transforms.collect(),
            vertex_buffers: Vec::new(),
            indices: Vec::new(),
            draws: Vec::new(),
            min: [0.0; 3],
            max: [0.0; 3],
        })
    }

    fn lamps(index: usize) -> Child {
        Child {
            name: "Lamps".into(),
            kind: ChildKind::Model,
            depth: 0,
            path: vec![index],
            place: [0.0; 3],
            light: None,
        }
    }

    fn holds(on_nodes: Vec<OnNode>) -> (Children, VehicleObject) {
        let children = Children {
            list: [lamps(0), lamps(1)].into(),
            animations: Vec::new(),
            on_nodes,
        };
        let mut object = VehicleObject::new(controls::ControlSet::new(Vec::new()));
        children.give(&mut object);
        (children, object)
    }

    #[test]
    fn children_of_one_name_have_their_own_parts() {
        let (children, object) = holds(Vec::new());
        assert_eq!(object.parts.len(), 2);
        let key = |index| script::child_key(Some(&children.list), &[index], "Lamps");
        assert!(object.parts.contains_key(&key(1).to_ascii_lowercase()));
        assert_ne!(key(0), key(1));
    }

    #[test]
    fn a_child_goes_along_with_its_node() {
        let nodes = nodes(&[("panto_3", 4.0)]);
        let (children, mut object) = holds(vec![OnNode {
            child: 1,
            node: "panto".into(),
            animated: true,
            from_node: Mat4::from_translation(glam::Vec3::new(0.0, 1.0, 0.0)),
        }]);
        let mut pose = nodes.rest_pose();
        nodes.pose_node(
            &mut pose,
            "panto_3",
            Some(glam::Vec3::new(9.0, 0.0, 0.0)),
            None,
            None,
        );
        nodes.solve(&mut pose);
        children.follow(&mut object, &nodes, &pose);
        assert_eq!(object.moved_places.get(&1), Some(&[9.0, 1.0, 0.0]));
        assert_eq!(object.moved_places.len(), 1);
    }
}
