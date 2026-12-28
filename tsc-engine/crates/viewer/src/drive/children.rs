//! What a vehicle's blueprint holds: the objects its scripts call, and the models seen from inside.

use glam::Mat4;
use script::{Child, ChildKind};

use super::*;

/// What a vehicle holds, for its scripts to call.
pub(super) struct Children {
    list: Rc<[Child]>,
    /// The animations of those that have any, by the child's place in the list.
    animations: Vec<(usize, String, Arc<assets::Animation>)>,
}

impl Children {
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
                self.list.push(Child {
                    name: child.name,
                    kind,
                    depth: self.above.len(),
                    place: matrix.w_axis.truncate().into(),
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
        above: Vec::new(),
    };
    found.add(object, Mat4::IDENTITY);
    Some(Children {
        list: found.list.into(),
        animations: found.animations,
    })
}

/// The children of a vehicle's blueprint that have a model seen only from inside: each with
/// its blueprint file.
pub(crate) fn cab_children(
    library: &Library,
    blueprint: &[u8],
) -> Vec<(world::Child, Vec<u8>, world::ObjectBlueprint)> {
    let Ok(vehicle) = world::ObjectBlueprint::read(blueprint) else {
        return Vec::new();
    };
    let children = vehicle.children.into_iter();
    children
        .filter_map(|child| {
            let id = &child.blueprint;
            let bytes = library
                .read_blueprint(&id.provider, &id.product, &id.path)?
                .ok()?;
            let part = world::ObjectBlueprint::read(&bytes).ok()?;
            let seen = part.internal_view && !part.is_editor_only() && part.geometry.is_some();
            seen.then_some((child, bytes, part))
        })
        .collect()
}
