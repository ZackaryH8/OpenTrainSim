//! Reading couplings, bogies and cab cameras from a blueprint.

use super::*;

impl CouplingBlueprint {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let coupling = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            Ok(Self {
                uncoupled: coupling
                    .find_text("UncoupledGeometry")
                    .unwrap_or_default()
                    .to_owned(),
                connections: coupling
                    .objects("CouplingConnection")
                    .map(|connection| {
                        let text =
                            |field| connection.find_text(field).unwrap_or_default().to_owned();
                        CouplingConnection {
                            kind: text("Type"),
                            coupled: text("CoupledGeometry"),
                            receiving: text("ReceivingGeometry"),
                            pivot: match connection.find_text("PivotType") {
                                Some("eMidPoint") => CouplingPivot::MidPoint,
                                Some("eReceivingPoint") => CouplingPivot::ReceivingPoint,
                                _ => CouplingPivot::Pivot,
                            },
                            joint: Joint::read(connection),
                            manual: connection.flag("ManualCoupling"),
                        }
                    })
                    .collect(),
            })
        })
    }
}

impl Default for Joint {
    /// What the game uses for numbers that are not in the file, and between couplings that have
    /// no connections at all (IDA 0x1805fb620 and 0x181293c80).
    fn default() -> Self {
        Self {
            min: 0.0,
            max: 0.1,
            target: 0.05,
            spring: 0.0,
            damping: 0.0,
            max_force: f32::MAX,
        }
    }
}

impl Joint {
    fn read(connection: View) -> Self {
        let number = |field, otherwise| connection.find_f32(field).unwrap_or(otherwise);
        let default = Self::default();
        Self {
            min: number("MinDistance", default.min),
            max: number("MaxDistance", default.max),
            target: number("TargetDistance", default.target),
            spring: number("SpringCoefficient", default.spring),
            damping: number("Damping", default.damping),
            max_force: number("MaxForce", default.max_force),
        }
    }

    /// The joint between two vehicles, from the couplings that face each other: `front` is on
    /// the one ahead (spec: `consist.md`, "Joint").
    pub fn between(front: Option<&CouplingBlueprint>, behind: Option<&CouplingBlueprint>) -> Self {
        let front = front.map_or(&[][..], |coupling| &coupling.connections);
        let behind = behind.map_or(&[][..], |coupling| &coupling.connections);
        let kinds = |list: &[CouplingConnection]| -> Vec<String> {
            list.iter().map(|c| c.kind.clone()).collect()
        };
        matching_connection(&kinds(front), &kinds(behind))
            .map(|index| &front[index])
            .or(front.first())
            .or(behind.first())
            .map_or(Self::default(), |connection| connection.joint)
    }
}

/// Which of a coupling's connections joins it to another: the first whose type is, whatever the
/// case, one of the `other`'s.
pub fn matching_connection<T: AsRef<str>>(own: &[T], other: &[T]) -> Option<usize> {
    own.iter().position(|own| {
        other
            .iter()
            .any(|other| own.as_ref().eq_ignore_ascii_case(other.as_ref()))
    })
}

/// Whether two couplings that meet can be joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compatibility {
    /// They have no type in common.
    None,
    /// They join as they touch.
    Automatic,
    /// They touch and wait for someone to join them.
    Manual,
}

impl Compatibility {
    /// Of the two couplings that face each other (spec: `consist.md`, rule 16). A vehicle with
    /// no coupling there joins by itself. With `any_type`, all types count as the same
    /// (the player's `GameplayCouplingOverride` option).
    pub fn between(
        own: Option<&CouplingBlueprint>,
        other: Option<&CouplingBlueprint>,
        any_type: bool,
    ) -> Self {
        let (Some(own), Some(other)) = (own, other) else {
            return Self::Automatic;
        };
        let pair = own.connections.iter().find_map(|own| {
            let mut others = other.connections.iter();
            Some((
                own,
                others.find(|other| any_type || own.kind.eq_ignore_ascii_case(&other.kind))?,
            ))
        });
        match pair {
            None => Self::None,
            Some((own, other)) if own.manual || other.manual => Self::Manual,
            Some(_) => Self::Automatic,
        }
    }
}

impl CouplingBlueprint {
    /// Whether this coupling is never undone: its one connection is a `bar` (spec: `consist.md`,
    /// rule 18).
    pub fn is_fixed(&self) -> bool {
        matches!(&self.connections[..], [only] if only.kind.eq_ignore_ascii_case("bar"))
    }
}

pub(super) fn read_coupling_end(
    body: View,
    blueprint: &str,
    pivot: &str,
    receiving: &str,
) -> Option<CouplingEnd> {
    let matrix = |field: &str| -> [f32; 16] {
        let list = body
            .find(field)
            .map(|matrix| matrix.float_list("Element"))
            .unwrap_or_default();
        list.try_into().unwrap_or([
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ])
    };
    Some(CouplingEnd {
        blueprint: BlueprintId::find(body, blueprint)?,
        pivot: matrix(pivot),
        receiving: matrix(receiving),
    })
}

impl BogieBlueprint {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let bogie = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            Ok(Self {
                geometry: bogie.find_text("Geometry").unwrap_or_default().to_owned(),
                axles: bogie
                    .objects("Axle")
                    .filter_map(|axle| {
                        Some(Axle {
                            node: axle.find_text("NodeId").unwrap_or_default().to_owned(),
                            offset: axle.find_f32("HorizontalOffset").unwrap_or(0.0),
                            radius: axle.find_f32("Radius")?,
                        })
                    })
                    .collect(),
                pivot_offset: bogie
                    .objects("PivotOffset")
                    .next()
                    .and_then(|pivot| pivot.find_f32("HorizontalOffset"))
                    .unwrap_or(0.0),
                pivot_height: bogie
                    .objects("PivotOffset")
                    .next()
                    .and_then(|pivot| pivot.find_f32("VerticalOffset"))
                    .unwrap_or(0.0),
                suspension: [
                    bogie.find_f32("SuspensionStiffness").unwrap_or(8e9),
                    bogie.find_f32("SuspensionDamping").unwrap_or(6e7),
                ],
                powered: bogie.find_text("Powered") == Some("eTrue") || bogie.flag("Powered"),
            })
        })
    }
}

impl HeadOutCamera {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let camera = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let update = camera.object("UpdateComponent")?;
            Ok(Self {
                primary_left: update.find_text("PrimarySide") != Some("Right"),
                left: vector(update, "CameraLeftOffset")?,
                right: vector(update, "CameraRightOffset")?,
            })
        })
    }
}

impl CabCamera {
    /// The camera moved `by` metres forwards, for every viewpoint.
    pub fn shifted(mut self, by: f32) -> Self {
        for viewpoint in &mut self.viewpoints {
            viewpoint.offset[2] += by;
        }
        self
    }

    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let camera = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let update = camera.object("UpdateComponent")?;
            let number = |field, otherwise| update.find_f32(field).unwrap_or(otherwise);
            let seat = Viewpoint {
                offset: vector(update, "cameraOffset")?,
                direction: looking(update, "cameraDirection")?,
                turn: [
                    number("horizontalDirectionalFreedom", 0.0),
                    number("verticalDirectionalFreedom", 0.0),
                ],
                fov: [number("MinFOV", 0.4), number("MaxFOV", 1.0)],
                glides: [false; 2],
            };
            let mut viewpoints = vec![seat];
            if update.find_text("HasWindowCamera") == Some("eTrue") {
                viewpoints.push(Viewpoint {
                    offset: vector(update, "windowCameraOffset")?,
                    direction: looking(update, "windowCameraDirection")?,
                    fov: [
                        number("WindowMinFOV", seat.fov[0]),
                        number("WindowMaxFOV", seat.fov[1]),
                    ],
                    // The game always glides between the seat and the window.
                    glides: [true; 2],
                    ..seat
                });
            }
            for position in update.objects("TimelineEntry") {
                let number = |field, otherwise| position.find_f32(field).unwrap_or(otherwise);
                let glides = |field| position.find_text(field) == Some("eTrue");
                viewpoints.push(Viewpoint {
                    offset: vector(position, "CameraOffset")?,
                    // The Class 156's passenger camera names this field wrongly.
                    direction: match position.find("CameraDirection") {
                        Some(_) => looking(position, "CameraDirection")?,
                        None => [0.0, 0.0, 1.0],
                    },
                    turn: [
                        number("HorizontalDirectionalFreedom", 0.0),
                        number("VerticalDirectionalFreedom", 0.0),
                    ],
                    fov: [number("MinFOV", 0.4), number("MaxFOV", 1.0)],
                    glides: [glides("TransitionIn"), glides("TransitionOut")],
                });
            }
            let each = |prefix: &str| {
                ["X", "Y", "Z"].map(|axis| {
                    let field = format!("{prefix}{axis}Coefficient");
                    update.find_f32(&field).unwrap_or(0.0)
                })
            };
            let sway = Sway {
                spring: each("Spring"),
                damping: each("Damping"),
            };
            Ok(Self { viewpoints, sway })
        })
    }
}

fn vector(object: View, field: &'static str) -> Result<[f32; 3], Error> {
    let vector = object.object(field)?;
    Ok([vector.f32("X")?, vector.f32("Y")?, vector.f32("Z")?])
}

/// A direction to look in.
// ASSUMPTION(Q67): no direction means straight ahead (the Class 180's cab camera).
fn looking(object: View, field: &'static str) -> Result<[f32; 3], Error> {
    let direction = vector(object, field)?;
    Ok(if direction == [0.0; 3] {
        [0.0, 0.0, 1.0]
    } else {
        direction
    })
}
