//! What a rail vehicle weighs and how it pulls (spec: `physics.md`; formats: `bin-blueprint.md`).

use controls::{Difficulty, Lever, Notches, Setting};

use crate::animations::{self, VehicleAnimations};
use crate::cab::{self, CabElement};
use crate::view::{View, read};
use crate::{BlueprintId, Error};

/// The numbers of a vehicle's blueprint that the physics needs.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VehicleBlueprint {
    /// Tonnes. 0 if the file does not say.
    pub mass: f32,
    pub drag: f32,
    pub rolling_friction: f32,
    /// The model to draw, as named in blueprints (see `Library::find_model`). Empty if none.
    pub geometry: String,
    /// Metres from the origin to the front and back ends of the vehicle; the distance
    /// between them is its length. The origin need not be midway.
    pub front_pivot: f32,
    pub back_pivot: f32,
    /// Metres up from the origin to the front and back ends (`FrontPivotY`, `BackPivotY`): the
    /// height of the coupling camera's point.
    pub front_pivot_y: f32,
    pub back_pivot_y: f32,
    /// Metres from the origin up to the middle of the collision box (`CollisionCentreY`).
    pub collision_centre: f32,
    /// Metres the middle of the collision box lies ahead of the origin (`CollisionCentreX`). The
    /// game adds it to the Z of cab and passenger camera positions (IDA:
    /// `cCabCameraUpdate` 0x180984700 adds `cRailVehicle::GetCollisionCentre`'s X).
    pub collision_centre_x: f32,
    /// The collision box across and along, metres.
    pub collision_width: f32,
    pub collision_length: f32,
    /// Number list from the rail-vehicle component, relative to `Assets` and without extension.
    pub numbering_list: Option<String>,
    /// The engine simulation file, for vehicles that have one.
    pub engine_simulation: Option<BlueprintId>,
    /// The vehicle's own brakes, as coaches and wagons have them.
    pub brakes: BrakeBlueprints,
    /// The vehicle's controls, in file order (`ControlContainerComponent`).
    pub controls: Vec<Setting>,
    /// The parts of the cab the mouse can work, in blueprint order.
    pub cab_elements: Vec<CabElement>,
    /// The driver's cab camera file (`InteriorInterface`), for vehicles with a cab.
    pub cab_camera: Option<BlueprintId>,
    /// The model of the passenger view and its camera file (`CarriageInteriorInterface`).
    pub passenger_interior: String,
    pub passenger_camera: Option<BlueprintId>,
    pub head_out_camera: Option<BlueprintId>,
    /// The model of the cab seen from inside (`InteriorGeometryID`), as named in blueprints.
    /// Empty if there is none.
    pub cab_interior: String,
    /// The vehicle's Lua script (`ScriptComponent`): a path relative to `Assets`, with `\` between
    /// folders and no ending.
    pub script: Option<String>,
    /// The input mappers by difficulty level: stop-and-go, intermediate, expert. Names of mapper
    /// files, empty if the vehicle has none for that level.
    pub mappers: [String; 3],
    /// Its animations and the controls that move them.
    pub animations: VehicleAnimations,
    /// The couplers at the front and at the back, drawn where the vehicle ends.
    pub couplings: [Option<CouplingEnd>; 2],
    /// The bogies (`RailVehicleComponent/Bogey`), front first as the file lists them.
    pub bogies: Vec<Bogie>,
    /// The sound control each bogie plays (`BogieAudioControlName`), in the form of a
    /// `ProxyName`. Empty for none.
    pub bogie_audio: String,
    /// How much the cab shuts the outside sound out (`CabOcclusion` of the interior interface).
    pub cab_occlusion: Option<BlueprintId>,
}

/// One end of a vehicle: which coupling it has and where.
#[derive(Debug, Clone, PartialEq)]
pub struct CouplingEnd {
    pub blueprint: BlueprintId,
    /// Where the coupler is and which way it faces, in the vehicle's space: a row-major
    /// matrix, rotation in the first three rows and position in the last.
    pub pivot: [f32; 16],
    /// Where the other vehicle's coupler aims at, in the same form.
    pub receiving: [f32; 16],
}

/// Where a coupled model stands (`ePivotType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CouplingPivot {
    /// At the vehicle's own coupler.
    Pivot,
    /// Halfway between the two couplers, facing the other.
    MidPoint,
    /// At its own coupler, facing the other's receiving point.
    ReceivingPoint,
}

/// A way a coupling can join another (`cCouplingConnectionBlueprint`).
#[derive(Debug, Clone, PartialEq)]
pub struct CouplingConnection {
    /// Only couplings of the same type join.
    pub kind: String,
    /// The model drawn when joined, as named in blueprints. Empty if none.
    pub coupled: String,
    pub receiving: String,
    pub pivot: CouplingPivot,
}

/// A coupling (`cCouplingTypeBlueprint`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CouplingBlueprint {
    /// The model drawn while nothing is joined to it. Empty if none.
    pub uncoupled: String,
    pub connections: Vec<CouplingConnection>,
}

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

fn read_coupling_end(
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

/// A bogie and where it sits on its vehicle.
#[derive(Debug, Clone, PartialEq)]
pub struct Bogie {
    pub blueprint: BlueprintId,
    /// Metres forwards of the middle of the vehicle (`BogeyPivotX`).
    pub forward: f32,
    /// `BogeyPivotY`, metres up.
    pub up: f32,
}

/// A bogie: the wheels that turn as the vehicle moves (`cBogeyBlueprint`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BogieBlueprint {
    /// The bogie's own model node name prefix (`Geometry`).
    pub geometry: String,
    pub axles: Vec<Axle>,
    /// Metres forwards of the bogie's middle where the body rests (the first `PivotOffset`
    /// entry's `HorizontalOffset`); 0 if there is none.
    pub pivot_offset: f32,
}

/// One axle of a bogie.
#[derive(Debug, Clone, PartialEq)]
pub struct Axle {
    /// The model node that turns. Empty if none does.
    pub node: String,
    /// Metres forwards of the bogie's middle (`HorizontalOffset`).
    pub offset: f32,
    /// Metres. The node turns by distance travelled over this.
    pub radius: f32,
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
            })
        })
    }
}

/// Where the driver looks from, in a cab camera file.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CabCamera {
    /// Metres from the middle of the vehicle: X right, Y up, Z forwards.
    pub offset: [f32; 3],
    /// The way it looks at first, in the same axes.
    pub direction: [f32; 3],
    /// How far the head turns, radians: sideways and up or down.
    pub turn: [f32; 2],
    /// Vertical field of view limits, radians.
    pub fov: [f32; 2],
    /// The second viewpoint, at the window (`HasWindowCamera`).
    pub window: Option<Viewpoint>,
}

/// Somewhere a head can be, with the way it looks at first and its field of view limits.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Viewpoint {
    pub offset: [f32; 3],
    pub direction: [f32; 3],
    pub fov: [f32; 2],
}

/// Where the driver leans out, in a head out camera file.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HeadOutCamera {
    /// `PrimarySide` is `Left`.
    pub primary_left: bool,
    /// Metres from the middle of the vehicle, on each side.
    pub left: [f32; 3],
    pub right: [f32; 3],
}

impl HeadOutCamera {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let camera = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let update = camera.object("UpdateComponent")?;
            let vector = |field: &'static str| -> Result<[f32; 3], Error> {
                let vector = update.object(field)?;
                Ok([vector.f32("X")?, vector.f32("Y")?, vector.f32("Z")?])
            };
            Ok(Self {
                primary_left: update.find_text("PrimarySide") != Some("Right"),
                left: vector("CameraLeftOffset")?,
                right: vector("CameraRightOffset")?,
            })
        })
    }
}

impl CabCamera {
    /// The camera moved `by` metres forwards, for every viewpoint.
    pub fn shifted(mut self, by: f32) -> Self {
        self.offset[2] += by;
        if let Some(window) = &mut self.window {
            window.offset[2] += by;
        }
        self
    }

    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let camera = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let update = camera.object("UpdateComponent")?;
            let vector = |field: &'static str| -> Result<[f32; 3], Error> {
                let vector = update.object(field)?;
                Ok([vector.f32("X")?, vector.f32("Y")?, vector.f32("Z")?])
            };
            // ASSUMPTION(Q67): no direction means straight ahead (the Class 180's cab camera).
            let looking = |field: &'static str| -> Result<[f32; 3], Error> {
                let direction = vector(field)?;
                Ok(if direction == [0.0; 3] {
                    [0.0, 0.0, 1.0]
                } else {
                    direction
                })
            };
            let number = |field, otherwise| update.find_f32(field).unwrap_or(otherwise);
            let fov = [number("MinFOV", 0.4), number("MaxFOV", 1.0)];
            let window = if update.find_text("HasWindowCamera") == Some("eTrue") {
                Some(Viewpoint {
                    offset: vector("windowCameraOffset")?,
                    direction: looking("windowCameraDirection")?,
                    fov: [
                        number("WindowMinFOV", fov[0]),
                        number("WindowMaxFOV", fov[1]),
                    ],
                })
            } else {
                None
            };
            Ok(Self {
                offset: vector("cameraOffset")?,
                direction: looking("cameraDirection")?,
                turn: [
                    number("horizontalDirectionalFreedom", 0.0),
                    number("verticalDirectionalFreedom", 0.0),
                ],
                fov,
                window,
            })
        })
    }
}

impl VehicleBlueprint {
    /// Metres the origin lies behind the point midway between the two ends.
    pub fn origin_behind_middle(&self) -> f32 {
        (self.front_pivot + self.back_pivot) / 2.0
    }

    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let vehicle = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let body = vehicle.object("RailVehicleComponent")?;
            Ok(Self {
                mass: body.f32("Mass")?,
                drag: body.f32("DragCoefficient")?,
                rolling_friction: body.f32("RollingFrictionCoefficient")?,
                geometry: vehicle
                    .find("RenderComponent")
                    .and_then(|render| render.find_text("GeometryID"))
                    .unwrap_or_default()
                    .to_owned(),
                front_pivot: body.find_f32("FrontPivotX").unwrap_or(0.0),
                back_pivot: body.find_f32("BackPivotX").unwrap_or(0.0),
                front_pivot_y: body.find_f32("FrontPivotY").unwrap_or(0.0),
                back_pivot_y: body.find_f32("BackPivotY").unwrap_or(0.0),
                collision_centre: body.find_f32("CollisionCentreY").unwrap_or(0.0),
                collision_centre_x: body.find_f32("CollisionCentreX").unwrap_or(0.0),
                collision_width: body.find_f32("CollisionWidth").unwrap_or(0.0),
                collision_length: body.find_f32("CollisionLength").unwrap_or(0.0),
                numbering_list: body
                    .find("NumberingList")
                    .into_iter()
                    .chain(
                        body.direct_objects()
                            .filter_map(|component| component.find("NumberingList")),
                    )
                    .find_map(|list| {
                        list.find_text("CsvFile").or_else(|| {
                            list.direct_objects()
                                .find_map(|container| container.find_text("CsvFile"))
                        })
                    })
                    .map(str::to_owned),
                engine_simulation: vehicle
                    .find("EngineSimulationContainer")
                    .and_then(|container| BlueprintId::find(container, "EngineSimFile")),
                brakes: read_brakes(body),
                controls: vehicle
                    .find("ControlContainerComponent")
                    .map(read_controls)
                    .unwrap_or_default(),
                cab_elements: vehicle
                    .find("ControlContainerComponent")
                    .map(cab::read_elements)
                    .unwrap_or_default(),
                cab_interior: vehicle
                    .find("ControlContainerComponent")
                    .and_then(|container| container.find("InteriorInterface"))
                    .and_then(|interior| interior.find_text("InteriorGeometryID"))
                    .unwrap_or_default()
                    .to_owned(),
                cab_camera: vehicle
                    .find("ControlContainerComponent")
                    .and_then(|container| container.find("InteriorInterface"))
                    .and_then(|interior| BlueprintId::find(interior, "InteriorCamera")),
                passenger_interior: vehicle
                    .find("ControlContainerComponent")
                    .and_then(|container| container.find("CarriageInteriorInterface"))
                    .and_then(|interior| interior.find_text("InteriorGeometryID"))
                    .unwrap_or_default()
                    .to_owned(),
                passenger_camera: vehicle
                    .find("ControlContainerComponent")
                    .and_then(|container| container.find("CarriageInteriorInterface"))
                    .and_then(|interior| BlueprintId::find(interior, "InteriorCamera")),
                head_out_camera: BlueprintId::find(body, "HeadOutCameraBlueprint"),
                cab_occlusion: vehicle
                    .find("ControlContainerComponent")
                    .and_then(|container| container.find("InteriorInterface"))
                    .and_then(|interior| BlueprintId::find(interior, "CabOcclusion")),
                script: read_script(vehicle),
                couplings: [
                    read_coupling_end(
                        body,
                        "FrontCouplingBlueprintID",
                        "FrontCouplingPivot",
                        "FrontCouplingReceivingPoint",
                    ),
                    read_coupling_end(
                        body,
                        "RearCouplingBlueprintID",
                        "RearCouplingPivot",
                        "RearCouplingReceivingPoint",
                    ),
                ],
                bogies: body
                    .objects("Bogey")
                    .filter_map(|bogie| {
                        Some(Bogie {
                            blueprint: BlueprintId::find(bogie, "BogeyBlueprint")?,
                            forward: bogie.find_f32("BogeyPivotX").unwrap_or(0.0),
                            up: bogie.find_f32("BogeyPivotY").unwrap_or(0.0),
                        })
                    })
                    .collect(),
                bogie_audio: body
                    .find_text("BogieAudioControlName")
                    .unwrap_or_default()
                    .to_owned(),
                animations: animations::read(vehicle, vehicle.find("ControlContainerComponent")),
                mappers: ["StopgoRemapper", "IntermediateRemapper", "ExpertRemapper"]
                    .map(|field| body.find_text(field).unwrap_or_default().to_owned()),
            })
        })
    }
}

/// Vehicle numbers from a `cCSVArray` numbering list.
pub fn read_numbering_list(bytes: &[u8]) -> Result<Vec<String>, Error> {
    read(bytes, |root| {
        Ok(root
            .expect("cCSVArray")?
            .objects("CSVItem")
            .filter_map(|item| {
                item.find_text("Name")
                    .or_else(|| item.find("cCSVItem")?.find_text("Name"))
                    .map(str::to_owned)
            })
            .collect())
    })
}

/// The script a blueprint names, if any.
fn read_script(blueprint: View) -> Option<String> {
    blueprint
        .find("ScriptComponent")
        .and_then(|component| component.find_text("Name"))
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

/// The controls in a `ControlContainerComponent`.
fn read_controls(container: View) -> Vec<Setting> {
    container
        .objects("ControlValues")
        .filter_map(|value| {
            let mut setting = Setting::new(
                value.find_text("ControlName")?,
                value.find_f32("MinimumValue")?,
                value.find_f32("MaximumValue")?,
                value.find_f32("DefaultValue").unwrap_or(0.0),
            );
            setting.apply_to_consist = value.find_text("ApplyToConsist") == Some("eTrue");
            setting.levers = value
                .objects("InterfaceElements")
                .filter_map(read_lever)
                .collect();
            // The engine takes the first irregular notched element of the control, whatever its
            // difficulty (IDA: the notch finder at 0x180c42b00).
            setting.identifiers = value
                .objects("InterfaceElements")
                .find(|element| {
                    element.class() == "cControlContainerBlueprint::cInteriorIrregularNotchedLever"
                })
                .map(|element| {
                    element
                        .objects("Notch")
                        .filter_map(|notch| {
                            Some((
                                notch.find_text("Identifier")?.to_owned(),
                                notch.find_f32("Value")?,
                            ))
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(setting)
        })
        .collect()
}

/// A lever, button or dial a player can move. Gauges and slave outputs are not levers.
fn read_lever(element: View) -> Option<Lever> {
    let is_true = |field| element.find_text(field) == Some("eTrue");
    let notches = match element.class() {
        "cControlContainerBlueprint::cInteriorLever"
        | "cControlContainerBlueprint::cInteriorPushButton"
        | "cControlContainerBlueprint::cInteriorDuoSwitch"
        | "cControlContainerBlueprint::cInteriorTriSwitch"
        | "cControlContainerBlueprint::cInteriorMultiRefLever" => Notches::None,
        "cControlContainerBlueprint::cInteriorNotchedLever" => {
            Notches::Even(element.find_f32("NumberOfNotches").unwrap_or(0.0).max(0.0) as u32)
        }
        "cControlContainerBlueprint::cInteriorIrregularNotchedLever" => Notches::Listed(
            element
                .objects("Notch")
                .filter_map(|notch| notch.find_f32("Value"))
                .collect(),
        ),
        _ => return None,
    };
    Some(Lever {
        difficulty: element
            .find_text("DifficultyType")
            .and_then(Difficulty::parse)?,
        speed: element.find_f32("DigitalInputSensitivity").unwrap_or(0.0),
        notches,
        rest_in_notch: is_true("RestInNotchedPosition"),
        auto_release: is_true("AutoRelease"),
    })
}

/// How an engine turns its controls into force.
#[derive(Debug, Clone, PartialEq)]
pub enum Traction {
    Electric {
        /// Thousands of pounds-force.
        max_force: f32,
        /// Miles per hour.
        max_speed: f32,
        /// `TractiveForceVSpeed`, relative to `Assets`, with no ending.
        force_by_speed: String,
    },
    /// A diesel-electric engine (spec: Traction: diesel-electric vehicles).
    Diesel {
        max_force: f32,
        max_speed: f32,
        /// The summed `MaxPowerAtRail` of the power units, kW.
        power: f32,
        has_thyristor_control: bool,
        /// Seconds to build up to `max_force`.
        time_to_max_force: f32,
        force_by_speed: String,
        /// `TractiveEffortVThrottle`; empty if the file has none.
        force_by_throttle: String,
    },
    /// A geared or hydraulic diesel, such as the Class 166 (spec: Traction: diesel-geared).
    Geared {
        max_force: f32,
        max_continuous_force: f32,
        max_speed: f32,
        has_thyristor_control: bool,
        time_to_max_force: f32,
        /// `TractiveEffortVThrottle`; empty if the file has none.
        force_by_throttle: String,
        /// `TractiveEffortVsGearProportion`; empty if the file has none.
        gear_proportion: String,
        units: Vec<GearedUnit>,
    },
    /// Steam and the rest: the class in the file.
    Other(String),
}

/// One power unit of a geared engine.
#[derive(Debug, Clone, PartialEq)]
pub struct GearedUnit {
    pub idle_rpm: f32,
    pub max_rpm: f32,
    pub rpm_change_per_second: f32,
    /// Each gear's `MaxSpeed` and `MaximumTractiveEffort`.
    pub gears: Vec<(f32, f32)>,
}

impl Default for Traction {
    fn default() -> Self {
        Self::Other(String::new())
    }
}

/// `cBrakeControlBlueprint`: the driver's brake valve.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BrakeControlBlueprint {
    /// The control that moves the valve, usually `TrainBrakeControl`.
    pub cab_control: String,
    pub max_quick_release_rate: f32,
    pub emergency_application_rate: f32,
    pub minimum_reduction_pressure: f32,
    pub full_service_pressure_drop: f32,
    pub max_pressure_drop_in_normal_application: f32,
    pub min_continuous_service_release_rate: f32,
}

/// `cBrakeDistributorBlueprint`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DistributorBlueprint {
    pub normal_full_release_pressure: f32,
    pub full_service_pressure: f32,
    pub train_pipe_control_ratio: f32,
    pub max_emergency_res_pressure: f32,
    pub max_aux_res_pressure: f32,
    pub emergency_application_pressure: f32,
}

/// `cTrainAirBrakeDataBlueprint`: a vehicle's air brake. Pressures are psi.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AirBrakeBlueprint {
    /// `EquipmentType` as the game numbers it (`eAirSinglePipe` 2, `eAirTwinPipe` 3, ...), 0 if unknown.
    pub equipment_type: u32,
    pub max_force_percent: f32,
    pub control: Option<BrakeControlBlueprint>,
    /// `Handbrake` `MaxForce`, pounds force; 0 without one.
    pub hand_brake_force: f32,
    pub graduated_release: bool,
    pub proportional: bool,
    pub max_release_rate: f32,
    pub max_application_rate: f32,
    pub max_cylinder_pressure: f32,
    pub pressure_for_max_force: f32,
    pub max_system_pressure: f32,
    pub min_system_pressure: f32,
    pub distributor: Option<DistributorBlueprint>,
    /// `EmergencyBraking`: reservoir pressure and charge rate.
    pub emergency: Option<(f32, f32)>,
    /// `AuxiliaryBraking`: charging rate and reservoir pressure.
    pub auxiliary: Option<(f32, f32)>,
    pub pressure_gained_from_one_pipe_pounds: f32,
    /// 0 none, 1 three-position, 2 four-position.
    pub retainer_type: u32,
    pub triple_valve_ratio: f32,
    pub retainer_slow_release_rate: f32,
}

/// `cBrakeAirSystemBlueprint`: the main reservoir.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AirSystemBlueprint {
    pub min_air_pressure: f32,
    pub cut_out_pressure: f32,
    pub restart_pressure: f32,
    pub reservoir_volume: f32,
    pub main_res_max_air_pressure: f32,
    /// The compressor's `PowerRating`; 0 without a compressor.
    pub compressor_power_rating: f32,
}

/// A vehicle's brake assemblies (`TrainBrakeAssembly`, `LocoBrakeAssembly`). A dual train brake
/// has both `air` and `vacuum`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BrakeBlueprints {
    pub air: Option<AirBrakeBlueprint>,
    /// The vacuum train brake; the vacuum fields are the same as the air brake's.
    pub vacuum: Option<AirBrakeBlueprint>,
    pub loco: Option<AirBrakeBlueprint>,
}

/// `cDynamicBrakeBlueprint`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DynamicBrakeBlueprint {
    /// `DelayBeforeEngaging`, seconds.
    pub delay: f32,
    /// `MaxForce`, thousands of pounds-force.
    pub max_force: f32,
    /// `BrakeEffortVsSpeed`, relative to `Assets`, with no ending.
    pub effort_by_speed: String,
}

/// An engine simulation file, as far as the physics goes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EngineSimBlueprint {
    pub traction: Traction,
    /// `MaxForcePercentOfVehicleWeight` of the train brake, if the file has one.
    pub brake_percent: Option<f32>,
    pub brakes: BrakeBlueprints,
    pub dynamic_brake: Option<DynamicBrakeBlueprint>,
    /// `CylinderPressureForBrakeToCutPower`; 0 if the brake does not cut power.
    pub power_cut_pressure: f32,
    /// `AntiSlipBrakeCylinderPressure`.
    pub anti_slip_pressure: f32,
    pub air_system: Option<AirSystemBlueprint>,
    /// The engine simulation's Lua script, same form as [`VehicleBlueprint::script`].
    pub script: Option<String>,
}

impl EngineSimBlueprint {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let simulation = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let system = simulation
                .object("EngineSimComponent")?
                .object("SubSystem")?;
            let traction = if system.class() == "EngineSimulation::cElectricSubSystemBlueprint" {
                Traction::Electric {
                    max_force: system.f32("MaxForce")?,
                    max_speed: system.f32("MaxSpeed")?,
                    force_by_speed: system
                        .object("TractiveForceVSpeed")?
                        .text("CsvFile")?
                        .to_owned(),
                }
            } else if system.class() == "EngineSimulation::cDieselHydraulicSubSystemBlueprint" {
                let curve = |field: &'static str| {
                    system
                        .find(field)
                        .and_then(|container| container.find_text("CsvFile"))
                        .unwrap_or_default()
                        .to_owned()
                };
                Traction::Geared {
                    max_force: system.f32("MaxForce")?,
                    max_continuous_force: system.find_f32("MaxContinuousForce").unwrap_or(0.0),
                    max_speed: system.f32("MaxSpeed")?,
                    has_thyristor_control: system.flag("HasThyristorControl"),
                    time_to_max_force: system.find_f32("TimeToGetToMaxForce").unwrap_or(0.0),
                    force_by_throttle: curve("TractiveEffortVThrottle"),
                    gear_proportion: curve("TractiveEffortVsGearProportion"),
                    units: system
                        .objects("PowerUnit")
                        .map(|unit| GearedUnit {
                            idle_rpm: unit.find_f32("IdleRpm").unwrap_or(0.0),
                            max_rpm: unit.find_f32("MaxRpm").unwrap_or(0.0),
                            rpm_change_per_second: unit
                                .find_f32("MaxRpmChangePerSecond")
                                .unwrap_or(0.0),
                            gears: unit
                                .find("GearBox")
                                .map(|gearbox| {
                                    gearbox
                                        .objects("Gear")
                                        .map(|gear| {
                                            (
                                                gear.find_f32("MaxSpeed").unwrap_or(0.0),
                                                gear.find_f32("MaximumTractiveEffort")
                                                    .unwrap_or(0.0),
                                            )
                                        })
                                        .collect()
                                })
                                .unwrap_or_default(),
                        })
                        .collect(),
                }
            } else if system.class() == "EngineSimulation::cDieselElectricSubSystemBlueprint" {
                let units: f32 = system
                    .objects("PowerUnit")
                    .filter_map(|unit| unit.find_f32("MaxPowerAtRail"))
                    .sum();
                let curve = |field: &'static str| {
                    system
                        .find(field)
                        .and_then(|container| container.find_text("CsvFile"))
                        .unwrap_or_default()
                        .to_owned()
                };
                Traction::Diesel {
                    max_force: system.f32("MaxForce")?,
                    max_speed: system.f32("MaxSpeed")?,
                    power: if units > 0.0 {
                        units
                    } else {
                        system.find_f32("MaxPower").unwrap_or(0.0)
                    },
                    has_thyristor_control: system.flag("HasThyristorControl"),
                    time_to_max_force: system.find_f32("TimeToGetToMaxForce").unwrap_or(0.0),
                    force_by_speed: curve("TractiveForceVSpeed"),
                    force_by_throttle: curve("TractiveEffortVThrottle"),
                }
            } else {
                Traction::Other(system.class().to_owned())
            };
            let brakes = read_brakes(system);
            let brake_percent = system
                .find("TrainBrakeAssembly")
                .and_then(|brake| brake.find("BrakeType"))
                .and_then(|kind| kind.find_f32("MaxForcePercentOfVehicleWeight"))
                .or_else(|| {
                    brakes
                        .air
                        .as_ref()
                        .or(brakes.vacuum.as_ref())
                        .map(|brake| brake.max_force_percent)
                });
            Ok(Self {
                traction,
                brake_percent,
                brakes,
                // The game keeps one dynamic brake: the last of the list.
                dynamic_brake: system.objects("DynamicBrakesSystem").last().map(|dynamic| {
                    DynamicBrakeBlueprint {
                        delay: dynamic.find_f32("DelayBeforeEngaging").unwrap_or(0.0),
                        max_force: dynamic.find_f32("MaxForce").unwrap_or(0.0),
                        effort_by_speed: dynamic
                            .find("BrakeEffortVsSpeed")
                            .and_then(|curve| curve.find_text("CsvFile"))
                            .unwrap_or_default()
                            .to_owned(),
                    }
                }),
                power_cut_pressure: system
                    .find_f32("CylinderPressureForBrakeToCutPower")
                    .unwrap_or(0.0),
                anti_slip_pressure: system
                    .find_f32("AntiSlipBrakeCylinderPressure")
                    .unwrap_or(0.0),
                air_system: system
                    .find("AirSystem")
                    .and_then(|air| {
                        air.find("EngineSimulation::cBrakeAirSystemBlueprint")
                            .or(Some(air))
                    })
                    .and_then(read_air_system),
                script: read_script(simulation),
            })
        })
    }
}

/// The brake assemblies held by `owner`: a sub-system, or a vehicle's rail component.
fn read_brakes(owner: View<'_>) -> BrakeBlueprints {
    let assembly = |name: &'static str| owner.find(name);
    let data = |brake: View<'_>| brake.find("BrakeType").and_then(read_air_brake);
    let mut brakes = BrakeBlueprints {
        loco: assembly("LocoBrakeAssembly").and_then(data),
        ..BrakeBlueprints::default()
    };
    let Some(train) = assembly("TrainBrakeAssembly") else {
        return brakes;
    };
    if let (Some(air), Some(vacuum)) = (train.find("AirBrake"), train.find("VacuumBrake")) {
        brakes.air = read_air_brake(air);
        brakes.vacuum = read_air_brake(vacuum);
        // Both halves of a dual brake take the air half's force (IDA 0x180be97f0).
        if let (Some(air), Some(vacuum)) = (&brakes.air, &mut brakes.vacuum) {
            vacuum.max_force_percent = air.max_force_percent;
        }
    } else if let Some(brake) = data(train) {
        if matches!(brake.equipment_type, 4 | 5 | 9) {
            brakes.vacuum = Some(brake);
        } else {
            brakes.air = Some(brake);
        }
    }
    brakes
}

fn equipment_type(name: &str) -> u32 {
    match name {
        "eSteam" => 1,
        "eAirSinglePipe" => 2,
        "eAirTwinPipe" => 3,
        "eVacuumSinglePipe" => 4,
        "eVacuumTwinPipe" => 5,
        "eElectroPneumatic" => 6,
        "eElectronicallyControlledPneumatic" => 7,
        "eAirPiped" => 8,
        "eVacuumPiped" => 9,
        _ => 0,
    }
}

fn read_air_brake(data: View<'_>) -> Option<AirBrakeBlueprint> {
    // Only the air brake has these fields.
    let max_system_pressure = data.find_f32("MaxSystemPressure")?;
    let control = data.find("Control").and_then(|control| {
        Some(BrakeControlBlueprint {
            cab_control: control.find_text("CabControlName")?.to_owned(),
            max_quick_release_rate: control.find_f32("MaxQuickReleaseRate").unwrap_or(0.0),
            emergency_application_rate: control.find_f32("EmergencyApplicationRate").unwrap_or(0.0),
            minimum_reduction_pressure: control.find_f32("MinimumReductionPressure").unwrap_or(0.0),
            full_service_pressure_drop: control.find_f32("FullServicePressureDrop").unwrap_or(0.0),
            max_pressure_drop_in_normal_application: control
                .find_f32("MaxPressureDropInNormalApplication")
                .unwrap_or(0.0),
            min_continuous_service_release_rate: control
                .find_f32("MinContinuousServiceReleaseRate")
                .unwrap_or(0.0),
        })
    });
    let distributor = data.find("Distributor").map(|d| DistributorBlueprint {
        normal_full_release_pressure: d.find_f32("NormalFullReleasePressure").unwrap_or(0.0),
        full_service_pressure: d.find_f32("FullServicePressure").unwrap_or(0.0),
        train_pipe_control_ratio: d.find_f32("TrainPipeControlRatio").unwrap_or(0.0),
        max_emergency_res_pressure: d.find_f32("MaxEmergencyResPressure").unwrap_or(0.0),
        max_aux_res_pressure: d.find_f32("MaxAuxResPressure").unwrap_or(0.0),
        emergency_application_pressure: d.find_f32("EmergencyApplicationPressure").unwrap_or(0.0),
    });
    let emergency = data.find("EmergencyBraking").map(|e| {
        (
            e.find_f32("ReservoirPressure").unwrap_or(0.0),
            e.find_f32("ChargeRate").unwrap_or(0.0),
        )
    });
    let auxiliary = data.find("AuxiliaryBraking").map(|a| {
        (
            a.find_f32("MaxChargingRate").unwrap_or(0.0),
            a.find_f32("MaxReservoirPressure").unwrap_or(0.0),
        )
    });
    Some(AirBrakeBlueprint {
        equipment_type: data.find_text("EquipmentType").map_or(0, equipment_type),
        max_force_percent: data
            .find_f32("MaxForcePercentOfVehicleWeight")
            .unwrap_or(0.0),
        control,
        hand_brake_force: data
            .find("Handbrake")
            .and_then(|hand| hand.find_f32("MaxForce"))
            .unwrap_or(0.0),
        graduated_release: data.flag("GraduatedRelease")
            || data.find_text("GraduatedRelease") == Some("eTrue"),
        proportional: data.flag("ProportionalBrake")
            || data.find_text("ProportionalBrake") == Some("eTrue"),
        max_release_rate: data.find_f32("MaxReleaseRate").unwrap_or(0.0),
        max_application_rate: data.find_f32("MaxApplicationRate").unwrap_or(0.0),
        max_cylinder_pressure: data.find_f32("MaxCylinderPressure").unwrap_or(0.0),
        pressure_for_max_force: data.find_f32("PressureForMaxForce").unwrap_or(0.0),
        max_system_pressure,
        min_system_pressure: data.find_f32("MinSystemPressure").unwrap_or(0.0),
        distributor,
        emergency,
        auxiliary,
        pressure_gained_from_one_pipe_pounds: data
            .find_f32("PressureGainedFromOnePipePounds")
            .unwrap_or(0.0),
        retainer_type: match data.find_text("RetainerType") {
            Some("e3PositionRetainer") => 1,
            Some("e4PositionRetainer") => 2,
            _ => 0,
        },
        triple_valve_ratio: data.find_f32("TripleValveRatio").unwrap_or(0.0),
        retainer_slow_release_rate: data.find_f32("RetainerSlowReleaseRate").unwrap_or(0.0),
    })
}

fn read_air_system(air: View<'_>) -> Option<AirSystemBlueprint> {
    Some(AirSystemBlueprint {
        min_air_pressure: air.find_f32("MinAirPressure").unwrap_or(0.0),
        cut_out_pressure: air.find_f32("CutOutPressure")?,
        restart_pressure: air.find_f32("RestartPressure").unwrap_or(0.0),
        reservoir_volume: air.find_f32("ReservoirVolume").unwrap_or(0.0),
        main_res_max_air_pressure: air.find_f32("MainResMaxAirPressure").unwrap_or(0.0),
        compressor_power_rating: air
            .find("Compressor")
            .and_then(|compressor| compressor.find_f32("PowerRating"))
            .unwrap_or(0.0),
    })
}

/// The points of a `.dcsv` curve, as `[x, y]` in file order.
pub fn read_curve(bytes: &[u8]) -> Result<Vec<[f32; 2]>, Error> {
    read(bytes, |root| {
        let curve = root.expect("cCSVArray")?;
        curve
            .objects("CSVItem")
            .map(|item| Ok([item.f32("X")?, item.f32("Y")?]))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AnimStyle;

    /// Reads the Class 166's real engine simulation: `cargo test -p world class_166_brake -- --ignored`.
    #[test]
    #[ignore = "needs the game's files"]
    fn class_166_brake() {
        let path = crate::install_dir().join("Assets/Kuju/RailSimulator/RailVehicles/Diesel/Class166/Default/Simulation/Class166 Engine Simulation.bin");
        let simulation = EngineSimBlueprint::read(&std::fs::read(path).unwrap()).unwrap();
        let brake = simulation.brakes.air.expect("an air brake");
        assert_eq!(brake.equipment_type, 3);
        assert_eq!(brake.max_system_pressure, 43.5);
        assert_eq!(
            brake.control.as_ref().unwrap().cab_control,
            "TrainBrakeControl"
        );
        assert_eq!(brake.control.unwrap().full_service_pressure_drop, 43.5);
        assert_eq!(brake.hand_brake_force, 10000.0);
        assert!(brake.graduated_release);
        assert_eq!(brake.auxiliary, Some((15.0, 100.0)));
        assert_eq!(
            brake.distributor.unwrap().emergency_application_pressure,
            43.5
        );
        assert_eq!(
            simulation.air_system.unwrap().main_res_max_air_pressure,
            140.0
        );
    }

    #[test]
    fn reads_dual_loco_and_dynamic_brakes() {
        let data = |kind: &str, percent: &str| {
            format!(
                r#"<cData><EquipmentType d:type="cDeltaString">{kind}</EquipmentType>
                <MaxForcePercentOfVehicleWeight d:type="sFloat32">{percent}</MaxForcePercentOfVehicleWeight>
                <ProportionalBrake d:type="cDeltaString">eTrue</ProportionalBrake>
                <MaxSystemPressure d:type="sFloat32">21</MaxSystemPressure></cData>"#
            )
        };
        let xml = format!(
            r#"<cBlueprintLoader {HEADER}><Blueprint><cEngineSimBlueprint><EngineSimComponent>
            <cComponent><SubSystem><cOther>
              <TrainBrakeAssembly><cDual>
                <VacuumBrake>{}</VacuumBrake><AirBrake>{}</AirBrake>
              </cDual></TrainBrakeAssembly>
              <LocoBrakeAssembly><cLoco><BrakeType>{}</BrakeType></cLoco></LocoBrakeAssembly>
              <DynamicBrakesSystem><cDynamic>
                <DelayBeforeEngaging d:type="sFloat32">2</DelayBeforeEngaging>
                <MaxForce d:type="sFloat32">80</MaxForce>
                <BrakeEffortVsSpeed><cCSVContainer><CsvFile d:type="cDeltaString">a\b</CsvFile>
                </cCSVContainer></BrakeEffortVsSpeed>
              </cDynamic></DynamicBrakesSystem>
              <CylinderPressureForBrakeToCutPower d:type="sFloat32">30</CylinderPressureForBrakeToCutPower>
            </cOther></SubSystem></cComponent></EngineSimComponent></cEngineSimBlueprint></Blueprint></cBlueprintLoader>"#,
            data("eVacuumSinglePipe", "50"),
            data("eAirSinglePipe", "66.5"),
            data("eAirSinglePipe", "70"),
        );
        let simulation = EngineSimBlueprint::read(xml.as_bytes()).unwrap();
        assert_eq!(simulation.brakes.vacuum.unwrap().max_force_percent, 66.5);
        assert_eq!(simulation.brakes.air.unwrap().equipment_type, 2);
        let loco = simulation.brakes.loco.unwrap();
        assert_eq!(loco.max_force_percent, 70.0);
        assert!(loco.proportional);
        let dynamic = simulation.dynamic_brake.unwrap();
        assert_eq!((dynamic.delay, dynamic.max_force), (2.0, 80.0));
        assert_eq!(dynamic.effort_by_speed, r"a\b");
        assert_eq!(simulation.power_cut_pressure, 30.0);
        assert_eq!(simulation.brake_percent, Some(66.5));
    }

    #[test]
    fn reads_a_bogie() {
        let xml = format!(
            r#"<?xml version="1.0" encoding="utf-8"?><cBlueprintLoader {HEADER}><Blueprint><cBogeyBlueprint>
            <Geometry d:type="cDeltaString">bo02</Geometry>
            <Axle>
              <cBogeyBlueprint-tag_sAxle><Radius d:type="sFloat32">0.582</Radius>
                <HorizontalOffset d:type="sFloat32">-1.25</HorizontalOffset>
                <NodeId d:type="cDeltaString">bo02wh01</NodeId></cBogeyBlueprint-tag_sAxle>
              <cBogeyBlueprint-tag_sAxle><Radius d:type="sFloat32">0.5</Radius>
                <NodeId d:type="cDeltaString"></NodeId></cBogeyBlueprint-tag_sAxle>
            </Axle></cBogeyBlueprint></Blueprint></cBlueprintLoader>"#
        );
        let bogie = BogieBlueprint::read(xml.as_bytes()).unwrap();
        assert_eq!(bogie.geometry, "bo02");
        assert_eq!(bogie.axles.len(), 2);
        assert_eq!(bogie.axles[0].offset, -1.25);
        assert_eq!(bogie.axles[0].node, "bo02wh01");
        assert_eq!(bogie.axles[0].radius, 0.582);
        assert_eq!(bogie.pivot_offset, 0.0);
    }

    const HEADER: &str = r#"xmlns:d="http://www.kuju.com/TnT/2003/Delta""#;

    #[test]
    fn reads_a_vehicle() {
        let xml = format!(
            r#"<cBlueprintLoader {HEADER}><Blueprint><cEngineBlueprint>
            <RailVehicleComponent><cEngineComponentBlueprint>
              <Mass d:type="sFloat32">44.2</Mass>
              <DragCoefficient d:type="sFloat32">5</DragCoefficient>
              <RollingFrictionCoefficient d:type="sFloat32">0.00232</RollingFrictionCoefficient>
            </cEngineComponentBlueprint></RailVehicleComponent>
            <EngineSimulationContainer><cEngineSimContainerBlueprint><EngineSimFile>
              <iBlueprintLibrary-cAbsoluteBlueprintID><BlueprintSetID>
                <iBlueprintLibrary-cBlueprintSetID><Provider>P</Provider><Product>Q</Product>
                </iBlueprintLibrary-cBlueprintSetID></BlueprintSetID>
                <BlueprintID>a\b.xml</BlueprintID></iBlueprintLibrary-cAbsoluteBlueprintID>
            </EngineSimFile></cEngineSimContainerBlueprint></EngineSimulationContainer>
            </cEngineBlueprint></Blueprint></cBlueprintLoader>"#
        );
        let vehicle = VehicleBlueprint::read(xml.as_bytes()).unwrap();
        assert_eq!(vehicle.mass, 44.2);
        assert_eq!(vehicle.rolling_friction, 0.00232);
        assert_eq!(vehicle.engine_simulation.unwrap().path, r"a\b.xml");
    }

    #[test]
    fn reads_scripts_and_mappers() {
        let xml = format!(
            r#"<cBlueprintLoader {HEADER}><Blueprint><cEngineBlueprint>
            <RailVehicleComponent><cEngineComponentBlueprint>
              <Mass d:type="sFloat32">1</Mass>
              <DragCoefficient d:type="sFloat32">1</DragCoefficient>
              <RollingFrictionCoefficient d:type="sFloat32">1</RollingFrictionCoefficient>
              <StopgoRemapper d:type="cDeltaString"></StopgoRemapper>
              <IntermediateRemapper d:type="cDeltaString">Cl166</IntermediateRemapper>
              <ExpertRemapper d:type="cDeltaString">Cl167</ExpertRemapper>
            </cEngineComponentBlueprint></RailVehicleComponent>
            <ScriptComponent><cScriptComponentBlueprint>
              <Name d:type="cDeltaString">K\P\Engine</Name>
            </cScriptComponentBlueprint></ScriptComponent>
            </cEngineBlueprint></Blueprint></cBlueprintLoader>"#
        );
        let vehicle = VehicleBlueprint::read(xml.as_bytes()).unwrap();
        assert_eq!(vehicle.mappers, ["", "Cl166", "Cl167"]);
        assert_eq!(vehicle.script.as_deref(), Some(r"K\P\Engine"));
    }

    #[test]
    fn reads_a_cab_camera() {
        let xml = format!(
            r#"<cBlueprintLoader {HEADER}><Blueprint><cCabCameraBlueprint>
            <UpdateComponent><cCabCameraUpdateBlueprint>
              <cameraOffset><cRVector3>
                <X d:type="sFloat32">-0.785</X><Y d:type="sFloat32">2.6</Y><Z d:type="sFloat32">8.8</Z>
              </cRVector3></cameraOffset>
              <cameraDirection><cRVector3>
                <X d:type="sFloat32">0</X><Y d:type="sFloat32">0</Y><Z d:type="sFloat32">1</Z>
              </cRVector3></cameraDirection>
              <horizontalDirectionalFreedom d:type="sFloat32">1.75</horizontalDirectionalFreedom>
              <MinFOV d:type="sFloat32">0.4</MinFOV>
            </cCabCameraUpdateBlueprint></UpdateComponent>
            </cCabCameraBlueprint></Blueprint></cBlueprintLoader>"#
        );
        let camera = CabCamera::read(xml.as_bytes()).unwrap();
        assert_eq!(camera.offset, [-0.785, 2.6, 8.8]);
        assert_eq!(camera.direction, [0.0, 0.0, 1.0]);
        assert_eq!(camera.turn, [1.75, 0.0]);
        assert_eq!(camera.fov, [0.4, 1.0]);

        let none = xml.replace(">1</Z>", ">0</Z>");
        let camera = CabCamera::read(none.as_bytes()).unwrap();
        assert_eq!(camera.direction, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn reads_the_controls() {
        let xml = format!(
            r#"<cBlueprintLoader {HEADER}><Blueprint><cEngineBlueprint>
            <RailVehicleComponent><cEngineComponentBlueprint>
              <Mass d:type="sFloat32">1</Mass>
              <DragCoefficient d:type="sFloat32">1</DragCoefficient>
              <RollingFrictionCoefficient d:type="sFloat32">1</RollingFrictionCoefficient>
            </cEngineComponentBlueprint></RailVehicleComponent>
            <ControlContainerComponent><cControlContainerBlueprint><ControlValues>
              <cControlContainerBlueprint-cControlValue>
                <ControlName d:type="cDeltaString">ThrottleAndBrake</ControlName>
                <DefaultValue d:type="sFloat32">-0.5</DefaultValue>
                <MinimumValue d:type="sFloat32">-1</MinimumValue>
                <MaximumValue d:type="sFloat32">1</MaximumValue>
                <InterfaceElements><cControlContainerBlueprint-cInteriorIrregularNotchedLever>
                  <DifficultyType d:type="cDeltaString">Expert</DifficultyType>
                  <DigitalInputSensitivity d:type="sFloat32">1</DigitalInputSensitivity>
                  <RestInNotchedPosition d:type="cDeltaString">eTrue</RestInNotchedPosition>
                  <Notch>
                    <cControlContainerBlueprint-cInteriorIrregularNotchedLever-cNotchData>
                      <Value d:type="sFloat32">0</Value>
                    </cControlContainerBlueprint-cInteriorIrregularNotchedLever-cNotchData>
                    <cControlContainerBlueprint-cInteriorIrregularNotchedLever-cNotchData>
                      <Value d:type="sFloat32">1</Value>
                    </cControlContainerBlueprint-cInteriorIrregularNotchedLever-cNotchData>
                  </Notch>
                </cControlContainerBlueprint-cInteriorIrregularNotchedLever></InterfaceElements>
              </cControlContainerBlueprint-cControlValue>
              <cControlContainerBlueprint-cControlValue>
                <ControlName d:type="cDeltaString">Speedo</ControlName>
                <MinimumValue d:type="sFloat32">0</MinimumValue>
                <MaximumValue d:type="sFloat32">150</MaximumValue>
              </cControlContainerBlueprint-cControlValue>
            </ControlValues></cControlContainerBlueprint></ControlContainerComponent>
            </cEngineBlueprint></Blueprint></cBlueprintLoader>"#
        );
        let vehicle = VehicleBlueprint::read(xml.as_bytes()).unwrap();
        assert_eq!(vehicle.controls.len(), 2);
        let lever = &vehicle.controls[0];
        assert_eq!(
            (lever.name.as_str(), lever.default),
            ("ThrottleAndBrake", -0.5)
        );
        assert_eq!(lever.levers.len(), 1);
        assert_eq!(lever.levers[0].notches, Notches::Listed(vec![0.0, 1.0]));
        assert!(lever.levers[0].rest_in_notch && !lever.levers[0].auto_release);
        assert!(vehicle.controls[1].levers.is_empty());
    }

    #[test]
    fn reads_animations_and_what_moves_them() {
        let xml = format!(
            r#"<cBlueprintLoader {HEADER}><Blueprint><cEngineBlueprint>
            <RailVehicleComponent><cEngineComponentBlueprint>
              <Mass d:type="sFloat32">1</Mass>
              <DragCoefficient d:type="sFloat32">1</DragCoefficient>
              <RollingFrictionCoefficient d:type="sFloat32">1</RollingFrictionCoefficient>
            </cEngineComponentBlueprint></RailVehicleComponent>
            <RenderComponent><cAnimObjectRenderBlueprint><AnimSet>
              <iAnimObjectRenderBlueprint-cAnimation>
                <AnimationID d:type="cDeltaString">doors_l</AnimationID>
                <AnimationName d:type="cDeltaString">P\Q\doors_left</AnimationName>
              </iAnimObjectRenderBlueprint-cAnimation>
            </AnimSet></cAnimObjectRenderBlueprint></RenderComponent>
            <ControlContainerComponent><cControlContainerBlueprint><ControlValues>
              <cControlContainerBlueprint-cControlValue>
                <ControlName d:type="cDeltaString">DoorsLeft</ControlName>
                <MinimumValue d:type="sFloat32">0</MinimumValue>
                <MaximumValue d:type="sFloat32">1</MaximumValue>
                <InterfaceElements>
                  <cControlContainerBlueprint-cExteriorAnimation>
                    <DifficultyType d:type="cDeltaString">Intermediate</DifficultyType>
                    <AnimationID d:type="cDeltaString">doors_l</AnimationID>
                    <AnimStyle d:type="cDeltaString">Toggle</AnimStyle>
                  </cControlContainerBlueprint-cExteriorAnimation>
                  <cControlContainerBlueprint-cInteriorLever>
                    <DifficultyType d:type="cDeltaString">StopGo</DifficultyType>
                    <AnimationName d:type="cDeltaString">P\Q\lever</AnimationName>
                  </cControlContainerBlueprint-cInteriorLever>
                  <cControlContainerBlueprint-cInteriorVisibilityObject>
                    <DifficultyType d:type="cDeltaString">StopGo</DifficultyType>
                    <LowerVisibilityThreshold d:type="sFloat32">1</LowerVisibilityThreshold>
                    <UpperVisibilityThreshold d:type="sFloat32">2</UpperVisibilityThreshold>
                    <TransformName d:type="cDeltaString">lamp</TransformName>
                    <ThresholdType d:type="cDeltaString">Target</ThresholdType>
                  </cControlContainerBlueprint-cInteriorVisibilityObject>
                </InterfaceElements>
              </cControlContainerBlueprint-cControlValue>
            </ControlValues></cControlContainerBlueprint></ControlContainerComponent>
            </cEngineBlueprint></Blueprint></cBlueprintLoader>"#
        );
        let animations = VehicleBlueprint::read(xml.as_bytes()).unwrap().animations;
        assert_eq!(animations.named[0].id, "doors_l");
        assert_eq!(animations.named[0].path, r"P\Q\doors_left");
        let exterior = &animations.exterior[0];
        assert_eq!(
            (
                exterior.control.as_str(),
                exterior.style,
                exterior.difficulty
            ),
            ("DoorsLeft", AnimStyle::Toggle, Difficulty::Intermediate)
        );
        assert_eq!(animations.cab[0].path, r"P\Q\lever");
        let lamp = &animations.visibility[0];
        assert_eq!(
            (lamp.node.as_str(), lamp.lower, lamp.upper),
            ("lamp", 1.0, 2.0)
        );
        assert!(lamp.by_target);
    }

    #[test]
    fn reads_an_electric_engine_and_its_curve() {
        let xml = format!(
            r#"<cBlueprintLoader {HEADER}><Blueprint><cEngineSimBlueprint>
            <EngineSimComponent><cEngineSimComponentBlueprint><SubSystem>
              <EngineSimulation-cElectricSubSystemBlueprint>
                <MaxForce d:type="sFloat32">15</MaxForce>
                <MaxSpeed d:type="sFloat32">110</MaxSpeed>
                <TractiveForceVSpeed><cCSVContainer>
                  <CsvFile d:type="cDeltaString">P\Q\Curve</CsvFile>
                </cCSVContainer></TractiveForceVSpeed>
              </EngineSimulation-cElectricSubSystemBlueprint>
            </SubSystem></cEngineSimComponentBlueprint></EngineSimComponent>
            </cEngineSimBlueprint></Blueprint></cBlueprintLoader>"#
        );
        let simulation = EngineSimBlueprint::read(xml.as_bytes()).unwrap();
        assert_eq!(
            simulation.traction,
            Traction::Electric {
                max_force: 15.0,
                max_speed: 110.0,
                force_by_speed: r"P\Q\Curve".to_owned()
            }
        );

        let csv = format!(
            r#"<cCSVArray {HEADER}><CSVItem>
            <cCSVItem><X d:type="sFloat32">0</X><Y d:type="sFloat32">42</Y></cCSVItem>
            <cCSVItem><X d:type="sFloat32">25</X><Y d:type="sFloat32">40</Y></cCSVItem>
            </CSVItem></cCSVArray>"#
        );
        assert_eq!(
            read_curve(csv.as_bytes()).unwrap(),
            [[0.0, 42.0], [25.0, 40.0]]
        );
    }

    #[test]
    fn reads_a_diesel_engine() {
        let xml = format!(
            r#"<cBlueprintLoader {HEADER}><Blueprint><cEngineSimBlueprint>
            <EngineSimComponent><cEngineSimComponentBlueprint><SubSystem>
              <EngineSimulation-cDieselElectricSubSystemBlueprint>
                <MaxForce d:type="sFloat32">55</MaxForce>
                <MaxSpeed d:type="sFloat32">140</MaxSpeed>
                <HasThyristorControl d:type="cDeltaString">eFalse</HasThyristorControl>
                <TimeToGetToMaxForce d:type="sFloat32">1</TimeToGetToMaxForce>
                <TractiveForceVSpeed><cCSVContainer>
                  <CsvFile d:type="cDeltaString">P\Q\Speed</CsvFile>
                </cCSVContainer></TractiveForceVSpeed>
                <TractiveEffortVThrottle><cCSVContainer>
                  <CsvFile d:type="cDeltaString">P\Q\Throttle</CsvFile>
                </cCSVContainer></TractiveEffortVThrottle>
                <PowerUnit><EngineSimulation-cDieselElectricPowerUnitBlueprint>
                  <MaxPowerAtRail d:type="sFloat32">750</MaxPowerAtRail>
                </EngineSimulation-cDieselElectricPowerUnitBlueprint></PowerUnit>
              </EngineSimulation-cDieselElectricSubSystemBlueprint>
            </SubSystem></cEngineSimComponentBlueprint></EngineSimComponent>
            </cEngineSimBlueprint></Blueprint></cBlueprintLoader>"#
        );
        let simulation = EngineSimBlueprint::read(xml.as_bytes()).unwrap();
        assert_eq!(
            simulation.traction,
            Traction::Diesel {
                max_force: 55.0,
                max_speed: 140.0,
                power: 750.0,
                has_thyristor_control: false,
                time_to_max_force: 1.0,
                force_by_speed: r"P\Q\Speed".to_owned(),
                force_by_throttle: r"P\Q\Throttle".to_owned(),
            }
        );
    }
}
#[cfg(test)]
mod coupling_tests {
    use super::*;
    #[test]
    #[ignore = "needs the game's files"]
    fn reads_the_156_couplings() {
        let r = crate::install_dir().join("Assets/AP/Class156Pack01/RailVehicles/Diesel");
        let r = r.display();
        let v = VehicleBlueprint::read(
            &std::fs::read(format!("{r}/Liveries/Northern_Spirit/156_DMSA.bin")).unwrap(),
        )
        .unwrap();
        let front = v.couplings[0].as_ref().unwrap();
        assert_eq!(&front.pivot[12..15], &[0.0, 0.910359, 10.0462]);
        let rear = v.couplings[1].as_ref().unwrap();
        assert_eq!(rear.pivot[0], -1.0);
        let c = CouplingBlueprint::read(
            &std::fs::read(format!(
                "{r}/CommonResource/Couplers/automatic_default_coupling.bin"
            ))
            .unwrap(),
        )
        .unwrap();
        assert!(c.uncoupled.ends_with("automatic_uncoupled"));
        assert_eq!(c.connections[0].pivot, CouplingPivot::MidPoint);
        assert_eq!(c.connections[0].kind, "automatic");
    }
}
