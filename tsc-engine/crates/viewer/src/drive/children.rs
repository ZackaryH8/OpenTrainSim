//! What a vehicle's blueprint holds: the objects its scripts call, and the models seen from inside.

use glam::Mat4;
use script::{Child, ChildKind, LightDefaults};

use super::*;

/// What a vehicle holds, for its scripts to call.
pub(super) struct Children {
    list: Rc<[Child]>,
    /// The animations of those that have any, by the child's place in the list.
    animations: Vec<(usize, String, Arc<assets::Animation>)>,
    /// Those that play all the time by themselves, such as a driver at the controls: the child's
    /// place in the list, and the animation.
    playing: Vec<(usize, String)>,
}

impl Children {
    /// Tells a vehicle of this kind what it holds. Each child that has a model has its own nodes
    /// and animations: the game gives each its own renderer (`cSceneryRender::Lua_ActivateNode`
    /// works on the one `Call("child:...")` reaches).
    /// `seed` is for where in them the animations start.
    pub fn give(&self, object: &mut VehicleObject, seed: &mut u32) {
        object.children = Some(self.list.clone());
        let models = self
            .list
            .iter()
            .filter(|child| child.kind == ChildKind::Model);
        for child in models {
            object
                .parts
                .entry(child.name.to_ascii_lowercase())
                .or_default();
        }
        for (child, name, animation) in &self.animations {
            let part = self.list[*child].name.to_ascii_lowercase();
            let part = object.parts.entry(part).or_default();
            part.clips.add(name, animation.clone());
        }
        for (child, name) in &self.playing {
            let part = self.list[*child].name.to_ascii_lowercase();
            let clips = &mut object.parts.entry(part).or_default().clips;
            // The game starts each somewhere in its first minute (IDA: `cAutoAnimation`).
            clips.set_wrapped(name, next_random(seed) as f32 / 32768.0 * 60.0);
            clips.play(name, true, 1.0);
        }
    }
}

/// The emission rate an emitter starts with. The game puts 0.0001 where the blueprint has 0.
fn emitter_rate(rate: f32) -> f32 {
    if rate == 0.0 { 0.0001 } else { rate }
}

/// The colour, range and cone a light's blueprint gives it.
fn light_defaults(light: &world::LightSpec) -> LightDefaults {
    LightDefaults {
        cone: match light.shape {
            world::LightShape::Spot { outer, inner } => Some([outer, inner]),
            world::LightShape::Point => None,
        },
        colour: light.colour,
        range: light.radius,
    }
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
    }

    impl Found<'_> {
        fn add(&mut self, object: world::ObjectBlueprint, to_vehicle: Mat4) {
            for child in object.children {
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
                let matrix = to_vehicle * Mat4::from_cols_array(&child.matrix);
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
                self.list.push(Child {
                    name: child.name,
                    kind,
                    depth: self.above.len(),
                    place: matrix.w_axis.truncate().into(),
                    light: inner.light.as_ref().map(light_defaults),
                    emitter_rate: inner.emission_rate.map(emitter_rate),
                });
                self.above.push(child.blueprint);
                self.add(inner, matrix);
                self.above.pop();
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
    };
    found.add(object, Mat4::IDENTITY);
    Some(Children {
        list: found.list.into(),
        animations: found.animations,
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
    /// Whether it is a child of another child.
    pub nested: bool,
}

/// The children of a vehicle's blueprint, to any depth, that have a model seen only from inside.
pub(crate) fn cab_children(library: &Library, blueprint: &[u8]) -> Vec<CabChild> {
    let Ok(vehicle) = world::ObjectBlueprint::read(blueprint) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let (mut above, to_vehicle) = (Vec::new(), Mat4::IDENTITY);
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
/// blueprints they are in.
fn add_cab_children(
    library: &Library,
    children: Vec<world::Child>,
    to_vehicle: Mat4,
    above: &mut Vec<world::BlueprintId>,
    found: &mut Vec<CabChild>,
) {
    for mut child in children {
        let id = &child.blueprint;
        // As in `children_of`: the game makes no child of a blueprint that it would be inside.
        if above.contains(id) {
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
        let id = child.blueprint.clone();
        if part.internal_view && !part.is_editor_only() && part.geometry.is_some() {
            child.matrix = matrix.to_cols_array();
            let nested = !above.is_empty();
            found.push(CabChild {
                child,
                bytes,
                part,
                nested,
            });
        }
        above.push(id);
        add_cab_children(library, inner, matrix, above, found);
        above.pop();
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
            .map(|found| (&*found.child.name, found.child.matrix[12], found.nested))
            .collect();
        let expected = [
            ("desk", 1.0, false),
            ("knob", 3.0, true),
            ("lamp", 24.0, true),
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
            place: [0.0; 3],
            light: None,
            emitter_rate: None,
        };
        let children = Children {
            list: [driver].into(),
            animations: vec![(0, "Drive".to_owned(), Arc::new(animation))],
            playing: vec![(0, "Drive".to_owned())],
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
            LightDefaults {
                colour: [0.5, 0.25, 0.0],
                range: 40.0,
                cone: None,
            }
        );
        spec.shape = LightShape::Spot {
            outer: 45.0,
            inner: 30.0,
        };
        let spot = light_defaults(&spec);
        assert_eq!(spot.cone, Some([45.0, 30.0]));
        assert_eq!((emitter_rate(0.0), emitter_rate(20.0)), (0.0001, 20.0));
    }
}
