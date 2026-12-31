//! The couplers drawn at the ends of vehicles (spec: `animation.md`, "Couplers").
//!
//! A vehicle blueprint names a coupling for each end, and a coupling names the model to draw
//! while nothing is joined to it and the one to draw once something is.

use std::collections::HashMap;
use std::path::Path;

use assets::Library;
use glam::{DVec3, Mat3, Mat4};
use render::{GpuModel, Placement, Renderer};
use world::{CouplingBlueprint, CouplingEnd, CouplingPivot, VehicleBlueprint, matching_connection};

use crate::loader::open_model;

/// What can join to a coupling.
#[derive(Clone)]
struct Join {
    coupled: Option<usize>,
    pivot: CouplingPivot,
}

/// One end of a vehicle.
#[derive(Clone)]
pub struct End {
    /// From the coupler to the vehicle, and the point the other coupler aims at.
    pivot: Mat4,
    receiving: Mat4,
    uncoupled: Option<usize>,
    /// The types it joins, one for each of `joins`.
    kinds: Vec<String>,
    joins: Vec<Join>,
}

/// Both ends of one vehicle: front, then back.
pub type Ends = [Option<End>; 2];

/// The coupler models of a train.
#[derive(Default)]
pub struct Couplers {
    pub models: Vec<GpuModel>,
    by_path: HashMap<std::path::PathBuf, Option<usize>>,
}

impl Couplers {
    fn model(&mut self, library: &Library, name: &str, renderer: &mut Renderer) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        let (path, _) = library.find_model(name)?;
        if let Some(&index) = self.by_path.get(&path) {
            return index;
        }
        let index = match open_model(&path, &[], renderer) {
            Ok((model, _)) => {
                self.models.push(model);
                Some(self.models.len() - 1)
            }
            Err(error) => {
                eprintln!("{error}");
                None
            }
        };
        self.by_path.insert(path, index);
        index
    }

    /// The ends of the vehicle that `blueprint` names.
    pub fn ends(&mut self, library: &Library, blueprint: &Path, renderer: &mut Renderer) -> Ends {
        let Some(vehicle) = assets::read_file(blueprint)
            .ok()
            .and_then(|bytes| VehicleBlueprint::read(&bytes).ok())
        else {
            return [None, None];
        };
        vehicle
            .couplings
            .map(|end| end.and_then(|end| self.end(library, &end, renderer)))
    }

    fn end(
        &mut self,
        library: &Library,
        end: &CouplingEnd,
        renderer: &mut Renderer,
    ) -> Option<End> {
        let coupling = read_coupling(library, end)?;
        let joins = coupling
            .connections
            .iter()
            .map(|connection| Join {
                coupled: self.model(library, &connection.coupled, renderer),
                pivot: connection.pivot,
            })
            .collect();
        Some(End {
            pivot: Mat4::from_cols_array(&end.pivot),
            receiving: Mat4::from_cols_array(&end.receiving),
            uncoupled: self.model(library, &coupling.uncoupled, renderer),
            kinds: coupling
                .connections
                .into_iter()
                .map(|connection| connection.kind)
                .collect(),
            joins,
        })
    }
}

/// The coupling at the end of a vehicle, from its file.
pub fn read_coupling(library: &Library, end: &CouplingEnd) -> Option<CouplingBlueprint> {
    let id = &end.blueprint;
    let bytes = library.read_blueprint(&id.provider, &id.product, &id.path)?;
    CouplingBlueprint::read(&bytes.ok()?).ok()
}

/// A vehicle as the couplers see it.
pub struct Car<'a> {
    pub place: Placement,
    pub flipped: bool,
    pub ends: &'a Ends,
}

/// Adds where each coupler model of a train stands to `places`, which are in the order of
/// `Couplers::models`.
pub fn places(places: &mut [Vec<Placement>], cars: &[Option<Car>]) {
    for (index, car) in cars.iter().enumerate() {
        let Some(car) = car else { continue };
        for (side, end) in car.ends.iter().enumerate() {
            let Some(end) = end else { continue };
            // The front of an unflipped vehicle faces the one before it in the train.
            let towards_front = (side == 0) != car.flipped;
            let partner = if towards_front {
                index.checked_sub(1)
            } else {
                Some(index + 1)
            }
            .and_then(|other| cars.get(other)?.as_ref());
            let partner = partner.and_then(|other| {
                // Its end that faces this vehicle.
                let facing = usize::from(towards_front != other.flipped);
                other.ends[facing].as_ref().map(|end| (other, end))
            });
            let own = pivot_place(&car.place, &end.pivot);
            let joined = partner.and_then(|(other, other_end)| {
                let join = &end.joins[matching_connection(&end.kinds, &other_end.kinds)?];
                Some((join, other, other_end))
            });
            match joined {
                Some((join, other, other_end)) => {
                    let Some(model) = join.coupled else { continue };
                    let theirs = pivot_place(&other.place, &other_end.pivot);
                    let target = match join.pivot {
                        CouplingPivot::ReceivingPoint => {
                            pivot_place(&other.place, &other_end.receiving).position
                        }
                        _ => theirs.position,
                    };
                    let at = match join.pivot {
                        CouplingPivot::MidPoint => (own.position + theirs.position) / 2.0,
                        _ => own.position,
                    };
                    let placement = match join.pivot {
                        CouplingPivot::Pivot => own,
                        _ => facing(at, target, own.axes),
                    };
                    places[model].push(placement);
                }
                None => {
                    if let Some(model) = end.uncoupled {
                        places[model].push(own);
                    }
                }
            }
        }
    }
}

/// Where a coupler stands: its matrix in the vehicle's space, in the world.
fn pivot_place(car: &Placement, pivot: &Mat4) -> Placement {
    let offset = car.axes * pivot.w_axis.truncate();
    Placement {
        position: car.position + DVec3::from(offset),
        axes: car.axes * Mat3::from_mat4(*pivot),
        palettes: [0; 2],
    }
}

/// At `at`, with its Z towards `target` and its Y as `like` has it.
fn facing(at: DVec3, target: DVec3, like: Mat3) -> Placement {
    let toward = (target - at).as_vec3();
    let up = like.y_axis;
    let z = if toward.length_squared() > 1e-8 {
        toward.normalize()
    } else {
        like.z_axis
    };
    // Left-handed: X is Y across Z.
    let x = up.cross(z);
    let x = if x.length_squared() > 1e-8 {
        x.normalize()
    } else {
        like.x_axis
    };
    let y = z.cross(x);
    Placement {
        position: at,
        axes: Mat3::from_cols(x, y, z),
        palettes: [0; 2],
    }
}
