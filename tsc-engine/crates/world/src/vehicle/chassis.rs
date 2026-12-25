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
                        }
                    })
                    .collect(),
            })
        })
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
                    direction: looking(position, "CameraDirection")?,
                    turn: [
                        number("HorizontalDirectionalFreedom", 0.0),
                        number("VerticalDirectionalFreedom", 0.0),
                    ],
                    fov: [number("MinFOV", 0.4), number("MaxFOV", 1.0)],
                    glides: [glides("TransitionIn"), glides("TransitionOut")],
                });
            }
            Ok(Self { viewpoints })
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
