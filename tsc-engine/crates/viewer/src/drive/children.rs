//! What a vehicle's blueprint holds: the objects its scripts call, and the models seen from inside.

use glam::Mat4;
use render::{NodePose, Nodes};
use script::{Child, ChildKind};
use signalling::light_defaults;

use super::*;

/// What a vehicle holds, for its scripts to call.
pub(super) struct Children {
    list: Rc<[Child]>,
    /// The animations of those that have any, by the child's place in the list.
    animations: Vec<(usize, String, Arc<assets::Animation>)>,
    /// Those that play all the time by themselves, such as a driver at the controls: the child's
    /// place in the list, and the animation.
    playing: Vec<(usize, String)>,
    /// Where they are, with nothing moved.
    places: Places,
    /// The emitters among them, by their place in the list.
    emitters: Vec<(usize, Arc<world::EmitterSpec>)>,
}

/// How a child stands in what holds it.
#[derive(Clone)]
struct Stand {
    /// Which child it is in, if not right in the vehicle.
    holder: Option<usize>,
    /// The model of its holder and the node there that it stands on.
    node: Option<(usize, usize)>,
    /// From the child to that node, or to its holder.
    matrix: Mat4,
}

/// A model with children on its nodes.
#[derive(Clone)]
struct Carrier {
    /// The key in [`VehicleObject::parts`] of the child it is of. `None` for the vehicle's own.
    part: Option<String>,
    nodes: Arc<Nodes>,
    pose: NodePose,
}

/// Where the children of one vehicle are.
#[derive(Clone, Default)]
struct Places {
    stands: Vec<Stand>,
    carriers: Vec<Carrier>,
}

impl Places {
    fn to_vehicle(&self, child: usize) -> Mat4 {
        let stand = &self.stands[child];
        let holder = stand
            .holder
            .map_or(Mat4::IDENTITY, |of| self.to_vehicle(of));
        let node = stand.node.map_or(Mat4::IDENTITY, |(model, node)| {
            let carrier = &self.carriers[model];
            carrier.nodes.node_matrix(Some(node), Some(&carrier.pose))
        });
        holder * node * stand.matrix
    }
}

impl script::Follower for Places {
    fn settle(&mut self, own: &animation::Clips, parts: &HashMap<String, script::ModelPart>) {
        for carrier in &mut self.carriers {
            let clips = match &carrier.part {
                None => Some(own),
                Some(part) => parts.get(part).map(|part| &part.clips),
            };
            let changes = clips.map(animation::Clips::pending).unwrap_or_default();
            if !changes.is_empty() {
                crate::animate::move_to(&carrier.nodes, &mut carrier.pose, &changes);
                carrier.nodes.solve(&mut carrier.pose);
            }
        }
    }

    fn matrix(&self, child: usize) -> [[f32; 4]; 4] {
        self.to_vehicle(child).to_cols_array_2d()
    }
}

impl Children {
    pub fn list(&self) -> &[Child] {
        &self.list
    }

    pub fn get(&self, child: usize) -> Option<&Child> {
        self.list.get(child)
    }

    /// The emitters, each with its place in the list and its matrix to the vehicle at rest.
    pub fn emitters(&self) -> Vec<(usize, Mat4, Arc<world::EmitterSpec>)> {
        let emitters = self.emitters.iter();
        emitters
            .map(|(child, spec)| (*child, self.places.to_vehicle(*child), spec.clone()))
            .collect()
    }

    /// Tells a vehicle of this kind what it holds. Each child that has a model has its own nodes
    /// and animations: the game gives each its own renderer (`cSceneryRender::Lua_ActivateNode`
    /// works on the one `Call("child:...")` reaches).
    /// `seed` is for where in them the animations start.
    pub fn give(&self, object: &mut VehicleObject, seed: &mut u32) {
        object.children = Some(self.list.clone());
        if !self.places.carriers.is_empty() {
            object.follower = Some(Box::new(self.places.clone()));
        }
        for (child, spec) in &self.emitters {
            let child = &self.list[*child];
            let key = script::child_key(Some(&self.list), &child.path, &child.name);
            let emitter = script::Emitter {
                rate: spec.rate,
                ..Default::default()
            };
            object.emitters.insert(key, emitter);
        }
        let models = self
            .list
            .iter()
            .filter(|child| child.kind == ChildKind::Model);
        for child in models {
            object.parts.entry(part_key(&self.list, child)).or_default();
        }
        for (child, name, animation) in &self.animations {
            let part = part_key(&self.list, &self.list[*child]);
            let part = object.parts.entry(part).or_default();
            part.clips.add(name, animation.clone());
        }
        for (child, name) in &self.playing {
            let part = part_key(&self.list, &self.list[*child]);
            let clips = &mut object.parts.entry(part).or_default().clips;
            // The game starts each somewhere in its first minute (IDA: `cAutoAnimation`).
            clips.set_wrapped(name, next_random(seed) as f32 / 32768.0 * 60.0);
            clips.play(name, true, 1.0);
        }
    }
}

/// The key of a child in [`VehicleObject::parts`].
fn part_key(list: &[Child], child: &Child) -> String {
    script::child_key(Some(list), &child.path, &child.name).to_ascii_lowercase()
}

/// Reads what a vehicle's blueprint holds, to any depth. `None` if it cannot be read.
pub(super) fn children_of(library: &Library, path: &Path) -> Option<Children> {
    struct Found<'a> {
        library: &'a Library,
        list: Vec<Child>,
        animations: Vec<(usize, String, Arc<assets::Animation>)>,
        playing: Vec<(usize, String)>,
        /// The blueprints it is in at the moment.
        above: Vec<world::BlueprintId>,
        /// Where in each of their children it is.
        path: Vec<usize>,
        stands: Vec<Stand>,
        /// The models with children on their nodes: whose each is, and its nodes.
        carriers: Vec<(Option<usize>, Nodes)>,
        emitters: Vec<(usize, Arc<world::EmitterSpec>)>,
    }

    impl Found<'_> {
        /// Adds what is in `object`, which is the child `holder` or the vehicle.
        fn add(&mut self, object: world::ObjectBlueprint, holder: Option<usize>) {
            let on_nodes = object.children.iter().any(|c| c.parent_node.is_some());
            let nodes = on_nodes.then(|| self.nodes(&object)).flatten();
            let carrier = nodes.map(|nodes| {
                self.carriers.push((holder, nodes));
                self.carriers.len() - 1
            });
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
                let node = carrier.zip(child.parent_node.as_deref());
                let node = node.and_then(|(carrier, name)| {
                    let nodes = &self.carriers[carrier].1;
                    Some((carrier, nodes.find_parent(name, object.animated_model)?))
                });
                self.stands.push(Stand {
                    holder,
                    node,
                    matrix: Mat4::from_cols_array(&child.matrix),
                });
                let kind = match inner.class.as_str() {
                    "cSoundBlueprint" => ChildKind::Sound,
                    "cEmitterBlueprint" => ChildKind::Emitter,
                    _ if inner.light.is_some() => ChildKind::Light,
                    _ => ChildKind::Model,
                };
                let own = inner.animation.as_ref();
                let named = &inner.named_animations;
                // One without a name still plays, so its path stands in.
                let unnamed = own.filter(|own| named.iter().all(|(_, path)| path != *own));
                let unnamed = unnamed.map(|path| (path.clone(), path.clone()));
                if let Some(own) = own {
                    let name = named.iter().find(|(_, path)| path == own);
                    let name = name.map_or(own, |(name, _)| name);
                    self.playing.push((self.list.len(), name.clone()));
                }
                for (name, path) in named.iter().chain(&unnamed) {
                    match self.library.read_animation(path) {
                        Some(Ok(animation)) => {
                            let animation = (self.list.len(), name.clone(), Arc::new(animation));
                            self.animations.push(animation);
                        }
                        Some(Err(error)) => eprintln!("animation {path}: {error}"),
                        None => eprintln!("animation {path}: not found"),
                    }
                }
                self.path.push(index);
                let this = self.list.len();
                let emitter = inner.emitter.clone().map(Arc::new);
                self.emitters.extend(emitter.map(|spec| (this, spec)));
                self.list.push(Child {
                    name: child.name,
                    kind,
                    depth: self.above.len(),
                    path: self.path.clone(),
                    place: [0.0; 3],
                    light: inner.light.as_ref().map(light_defaults),
                    emitter_rate: inner.emitter.as_ref().map(|emitter| emitter.rate),
                });
                self.above.push(child.blueprint);
                self.add(inner, Some(this));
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
        playing: Vec::new(),
        above: Vec::new(),
        path: Vec::new(),
        stands: Vec::new(),
        carriers: Vec::new(),
        emitters: Vec::new(),
    };
    found.add(object, None);
    let mut list = found.list;
    let carriers = found.carriers.into_iter().map(|(of, nodes)| Carrier {
        part: of.map(|of| part_key(&list, &list[of])),
        pose: nodes.rest_pose(),
        nodes: Arc::new(nodes),
    });
    let places = Places {
        carriers: carriers.collect(),
        stands: found.stands,
    };
    for (index, child) in list.iter_mut().enumerate() {
        child.place = places.to_vehicle(index).w_axis.truncate().into();
    }
    Some(Children {
        list: list.into(),
        animations: found.animations,
        places,
        emitters: found.emitters,
        playing: found.playing,
    })
}

/// A child of a vehicle that is only seen from inside.
pub(crate) struct CabChild {
    /// Its matrix is to the vehicle.
    pub child: world::Child,
    /// The blueprint file, and what was read from it.
    pub bytes: Vec<u8>,
    pub part: world::ObjectBlueprint,
    /// Which entry of each blueprint's children leads to it, as in [`Child`]. More than one for a
    /// child of another child.
    pub path: Vec<usize>,
}

/// The children of a vehicle's blueprint, to any depth, that have a model seen only from inside.
pub(crate) fn cab_children(library: &Library, blueprint: &[u8]) -> Vec<CabChild> {
    let Ok(vehicle) = world::ObjectBlueprint::read(blueprint) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let (mut above, to_vehicle) = ((Vec::new(), Vec::new()), Mat4::IDENTITY);
    add_cab_children(
        library,
        vehicle.children,
        to_vehicle,
        &mut above,
        &mut found,
    );
    found
}

/// Adds those of `children`, and of theirs, that [`cab_children`] wants. `above` has the
/// blueprints they are in, and which entry of each blueprint's children leads there.
fn add_cab_children(
    library: &Library,
    children: Vec<world::Child>,
    to_vehicle: Mat4,
    above: &mut (Vec<world::BlueprintId>, Vec<usize>),
    found: &mut Vec<CabChild>,
) {
    for (index, mut child) in children.into_iter().enumerate() {
        let id = &child.blueprint;
        // As in `children_of`: the game makes no child of a blueprint that it would be inside.
        if above.0.contains(id) {
            continue;
        }
        let bytes = library.read_blueprint(&id.provider, &id.product, &id.path);
        let Some(Ok(bytes)) = bytes else {
            continue;
        };
        let Ok(mut part) = world::ObjectBlueprint::read(&bytes) else {
            continue;
        };
        let matrix = to_vehicle * Mat4::from_cols_array(&child.matrix);
        let inner = std::mem::take(&mut part.children);
        above.0.push(child.blueprint.clone());
        above.1.push(index);
        if part.internal_view && !part.is_editor_only() && part.geometry.is_some() {
            child.matrix = matrix.to_cols_array();
            found.push(CabChild {
                child,
                bytes,
                part,
                path: above.1.clone(),
            });
        }
        add_cab_children(library, inner, matrix, above, found);
        above.0.pop();
        above.1.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cab_children_are_found_at_any_depth() {
        let root = std::env::temp_dir().join(format!("viewer-cab-{}", std::process::id()));
        let folder = root.join("P/Q");
        std::fs::create_dir_all(&folder).unwrap();
        // A blueprint with children, each `x` metres along from it.
        let blueprint = |internal: bool, children: &[(&str, f32)]| {
            let view = if internal { "InternalView" } else { "AllViews" };
            let children: String = children
                .iter()
                .map(|&(path, x)| {
                    let matrix = Mat4::from_translation(glam::Vec3::X * x).to_cols_array();
                    let matrix = matrix.map(|number| number.to_string()).join(" ");
                    format!(
                        r#"<c><ChildName>{path}</ChildName><BlueprintID><a><BlueprintSetID><b>
                        <Provider>P</Provider><Product>Q</Product></b></BlueprintSetID>
                        <BlueprintID>{path}.xml</BlueprintID></a></BlueprintID>
                        <Matrix d:numElements="16" d:elementType="sFloat32">{matrix}</Matrix></c>"#
                    )
                })
                .collect();
            format!(
                r#"<cBlueprintLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta"><Blueprint>
                <cSceneryBlueprint>
                <_object><cSceneryRenderBlueprint><GeometryID>P\Q\Box</GeometryID>
                <ViewType>{view}</ViewType></cSceneryRenderBlueprint></_object>
                <_container><cEntityContainerBlueprint><Children>{children}</Children>
                </cEntityContainerBlueprint></_container>
                </cSceneryBlueprint></Blueprint></cBlueprintLoader>"#
            )
        };
        let write = |name: &str, text: String| {
            std::fs::write(folder.join(format!("{name}.xml")), text).unwrap();
        };
        write("desk", blueprint(true, &[("knob", 2.0)]));
        // The knob holds the desk again, which is not made.
        write("knob", blueprint(true, &[("desk", 4.0)]));
        // A child only seen from inside of one that is seen from everywhere.
        write("body", blueprint(false, &[("lamp", 8.0)]));
        write("lamp", blueprint(true, &[]));
        let vehicle = blueprint(false, &[("desk", 1.0), ("body", 16.0)]);

        let found = cab_children(&Library::new(&root), vehicle.as_bytes());
        std::fs::remove_dir_all(&root).unwrap();
        let found: Vec<_> = found
            .iter()
            .map(|found| (&*found.child.name, found.child.matrix[12], &*found.path))
            .collect();
        let expected = [
            ("desk", 1.0, &[0][..]),
            ("knob", 3.0, &[0, 0]),
            ("lamp", 24.0, &[1, 0]),
        ];
        assert_eq!(found, expected);
    }

    use world::LightShape;

    #[test]
    fn a_driver_plays_without_a_script() {
        let animation = assets::Animation {
            name: "sit".to_owned(),
            duration: 2.0,
            tracks: Vec::new(),
        };
        let driver = Child {
            name: "Driver".to_owned(),
            kind: ChildKind::Model,
            depth: 1,
            path: vec![0],
            place: [0.0; 3],
            light: None,
            emitter_rate: None,
        };
        let children = Children {
            list: [driver].into(),
            animations: vec![(0, "Drive".to_owned(), Arc::new(animation))],
            playing: vec![(0, "Drive".to_owned())],
            places: Places::default(),
            emitters: Vec::new(),
        };
        let mut object = VehicleObject::new(ControlSet::new(Vec::new()));
        children.give(&mut object, &mut 1);
        let clips = &mut object.parts.get_mut("driver").unwrap().clips;
        let before = clips.time("Drive").unwrap();
        clips.advance(0.5);
        let after = clips.time("Drive").unwrap();
        assert!(((after - before).rem_euclid(2.0) - 0.5).abs() < 1e-4);
    }

    #[test]
    fn a_light_gives_the_colour_and_range_of_its_blueprint() {
        let mut spec = world::LightSpec {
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
            script::LightDefaults {
                colour: [0.5, 0.25, 0.0],
                range: 40.0,
                day_night: false,
                cone: None,
            }
        );
        spec.shape = LightShape::Spot {
            outer: 45.0,
            inner: 30.0,
        };
        let spot = light_defaults(&spec);
        assert_eq!(spot.cone, Some([45.0, 30.0]));
    }

    fn part(name: &str, path: &[usize]) -> Child {
        Child {
            name: name.into(),
            kind: ChildKind::Model,
            depth: path.len() - 1,
            path: path.to_vec(),
            place: [0.0; 3],
            light: None,
            emitter_rate: None,
        }
    }

    fn holds(list: Vec<Child>, places: Places) -> (Children, VehicleObject) {
        let children = Children {
            list: list.into(),
            animations: Vec::new(),
            playing: Vec::new(),
            places,
            emitters: Vec::new(),
        };
        let mut object = VehicleObject::new(controls::ControlSet::new(Vec::new()));
        children.give(&mut object, &mut 1);
        (children, object)
    }

    #[test]
    fn children_of_one_name_have_their_own_parts() {
        let twins = vec![part("Lamps", &[0]), part("Lamps", &[1])];
        let (children, object) = holds(twins, Places::default());
        assert_eq!(object.parts.len(), 2);
        let key = |index| script::child_key(Some(&children.list), &[index], "Lamps");
        assert!(object.parts.contains_key(&key(1).to_ascii_lowercase()));
        assert_ne!(key(0), key(1));
    }

    #[test]
    fn children_go_along_with_the_nodes_of_what_holds_them() {
        let shift = |x, y| Mat4::from_translation(glam::Vec3::new(x, y, 0.0));
        let carrier = |part: Option<&str>, x| {
            let nodes = Nodes::new(&assets::Model {
                materials: Vec::new(),
                transforms: vec![assets::Transform {
                    name: "arm".into(),
                    parent: None,
                    local: shift(x, 0.0).to_cols_array(),
                }],
                vertex_buffers: Vec::new(),
                indices: Vec::new(),
                draws: Vec::new(),
                min: [0.0; 3],
                max: [0.0; 3],
            });
            Carrier {
                part: part.map(str::to_owned),
                pose: nodes.rest_pose(),
                nodes: Arc::new(nodes),
            }
        };
        let stand = |holder, node, y| Stand {
            holder,
            node: Some((node, 0)),
            matrix: shift(0.0, y),
        };
        // The sparks stand on the pantograph's arm, and that on the vehicle's.
        let places = Places {
            stands: vec![stand(None, 0, 1.0), stand(Some(0), 1, 2.0)],
            carriers: vec![carrier(None, 4.0), carrier(Some("panto"), 10.0)],
        };
        let list = vec![part("Panto", &[0]), part("Sparks", &[0, 0])];
        let (_, mut object) = holds(list, places);
        let moves = |x| {
            Arc::new(assets::Animation {
                name: "move".into(),
                duration: 1.0,
                tracks: vec![assets::Track {
                    node: "arm".into(),
                    mirrored: false,
                    translations: vec![[0.0; 3], [x, 0.0, 0.0]],
                    rotations: Vec::new(),
                }],
            })
        };
        object.clips.add("move", moves(5.0));
        let clips = &mut object.parts.get_mut("panto").unwrap().clips;
        clips.add("move", moves(20.0));
        let place = |object: &mut VehicleObject, child: usize| {
            object.settle();
            let [x, y, ..] = object.follower.as_ref().unwrap().matrix(child)[3];
            [x, y]
        };
        assert_eq!(place(&mut object, 0), [4.0, 1.0]);
        assert_eq!(place(&mut object, 1), [14.0, 3.0]);
        object.clips.set_time("move", 1.0);
        assert_eq!(place(&mut object, 1), [15.0, 3.0]);
        let clips = &mut object.parts.get_mut("panto").unwrap().clips;
        clips.set_time("move", 1.0);
        assert_eq!(place(&mut object, 0), [5.0, 1.0]);
        assert_eq!(place(&mut object, 1), [25.0, 3.0]);
    }
}
