//! The sounds a piece of scenery makes, read from its blueprint and placed on the route.

use super::*;

/// Where a sound is from its object, with the route's adjustment of its children.
pub(super) fn sound_offset(sound: &KindSound, matrices: &[[f32; 16]]) -> Vec3 {
    let adjusted = match sound.mount {
        Some((slot, mount)) if slot < matrices.len() => {
            let own = Mat4::from_cols_array(&matrices[slot]);
            mount * own * mount.inverse() * sound.to_object
        }
        _ => sound.to_object,
    };
    adjusted.w_axis.truncate()
}

impl Loader {
    /// The sounds of a placed object.
    pub fn sounds(&self, entity: &Entity) -> Vec<SceneSound> {
        let (Some(placement), Some(id)) = (entity.placement, &entity.blueprint) else {
            return Vec::new();
        };
        let kind = self.kind_sounds(id, Self::DEPTH);
        if kind.sounds.is_empty() {
            return Vec::new();
        }
        let [x, z] = placement.position.metres();
        let origin = glam::DVec3::new(x, placement.height.into(), z);
        let axis = |index: usize| Vec3::from(placement.axes[index]) * placement.scale[index];
        let axes = Mat3::from_cols(axis(0), axis(1), axis(2));
        let cycle = kind.animation.as_ref().map(|(name, length)| {
            let at = Placement {
                position: origin,
                axes,
            };
            Cycle {
                controller: format!("AnimationTime_{name}"),
                length: *length,
                time: start_time(&at, *length),
            }
        });
        kind.sounds
            .iter()
            .map(|sound| {
                let offset = axes * sound_offset(sound, &entity.child_matrices);
                SceneSound {
                    sound: PlacedSound {
                        object: entity.id,
                        part: sound.part.clone(),
                        proxy: sound.proxy.clone(),
                        place: sound.place,
                        position: (origin + offset.as_dvec3()).to_array(),
                    },
                    cycle: cycle.clone(),
                }
            })
            .collect()
    }

    pub(super) fn kind_sounds(&self, id: &BlueprintId, depth: usize) -> Arc<KindSounds> {
        let key = BlueprintId {
            provider: id.provider.to_lowercase(),
            product: id.product.to_lowercase(),
            path: id.path.to_lowercase(),
        };
        // What cannot be read has been reported by the drawing of it.
        self.sounds.get(key, || {
            Arc::new(self.read_sounds(id, depth).unwrap_or_default())
        })
    }

    pub(super) fn read_sounds(&self, id: &BlueprintId, depth: usize) -> Option<KindSounds> {
        let bytes = self
            .library
            .read_blueprint(&id.provider, &id.product, &id.path)?
            .ok()?;
        if let Some(sound) = world::read_sound_blueprint(&bytes).ok().flatten() {
            return Some(KindSounds {
                sounds: vec![KindSound {
                    mount: None,
                    to_object: Mat4::IDENTITY,
                    part: Vec::new(),
                    proxy: sound.proxy,
                    place: sound.place,
                }],
                animation: None,
            });
        }
        let blueprint = ObjectBlueprint::read(&bytes).ok()?;
        let mut sounds = Vec::new();
        for (slot, child) in blueprint.made_children(id, |id| self.is_installed(id)) {
            if depth == 0 {
                break;
            }
            let to_parent = Mat4::from_cols_array(&child.matrix);
            let inner = self.kind_sounds(&child.blueprint, depth - 1);
            sounds.extend(inner.sounds.iter().map(|sound| KindSound {
                mount: Some((slot, to_parent)),
                to_object: to_parent * sound.to_object,
                part: [slot].iter().chain(&sound.part).copied().collect(),
                ..sound.clone()
            }));
        }
        let animation = blueprint.named_animations.first().and_then(|(name, path)| {
            let length = self.animation(path)?.duration;
            (length > 0.0).then(|| (name.clone(), length))
        });
        Some(KindSounds { sounds, animation })
    }
}
