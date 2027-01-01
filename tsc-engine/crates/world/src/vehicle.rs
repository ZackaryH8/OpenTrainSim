//! What a rail vehicle weighs and how it pulls (spec: `physics.md`; formats: `bin-blueprint.md`).
//!
//! This file holds the blueprint types and `VehicleBlueprint::read`. The children: `chassis` reads
//! couplings, bogies and cab cameras, `driver` the script and controls, `engine` the engine, and
//! `brakes` the brake equipment.

use controls::{Difficulty, Lever, Link, Notches, Setting};

use crate::animations::{self, VehicleAnimations};
use crate::cab::{self, CabElement};
use crate::view::{View, read};
use crate::{BlueprintId, Error};

mod brakes;
mod chassis;
use chassis::*;
pub use chassis::{Compatibility, matching_connection};
mod card;
pub use card::VehicleCard;
mod driver;
use driver::*;
mod engine;
use brakes::*;

/// The numbers of a vehicle's blueprint that the physics needs.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VehicleBlueprint {
    /// What the blueprint calls itself (`Name`).
    pub name: String,
    /// An engine, not a wagon or a tender.
    pub engine: bool,
    /// The game leaves the engine's emitters to its script (`ScriptDrivenParticles`).
    pub scripted_emitters: bool,
    /// Tonnes. 0 if the file does not say.
    pub mass: f32,
    pub drag: f32,
    pub rolling_friction: f32,
    /// `MaxComfortableAcceleration`, m/s². 0 if the file does not say.
    pub comfortable: f32,
    /// The model to draw, as named in blueprints (see `Library::find_model`). Empty if none.
    pub geometry: String,
    /// From where `geometry` is drawn. Seen from inside, it may be all there is of the cab's
    /// walls.
    pub body_view: BodyView,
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
    /// `EaseOfDerailment`: how high the body's weight sits in its box.
    pub ease_of_derailment: f32,
    /// The collision box across, up and along, metres.
    pub collision_width: f32,
    pub collision_height: f32,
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
    /// How many cabs it has, 0 to 2 (`NumberOfCabs` of the `InteriorInterface`): one if the file
    /// does not say. The second is at its back.
    pub cabs: usize,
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
    /// The sound control of its couplings (`CouplingAudioControlName`), the same way.
    pub coupling_audio: String,
    /// Its own driver's HUD, if it has one.
    pub hud: HudFiles,
    /// The node of its model that the head in a view hangs on (`AnimatedBodyNodeName`), such as a
    /// driver's seat that goes up and down. Empty for none.
    pub body_node: String,
    /// How much the cab shuts the outside sound out (`CabOcclusion` of the interior interface).
    pub cab_occlusion: Option<BlueprintId>,
}

/// The layouts a vehicle brings for the driver's HUD, relative to its product's folder. Empty for
/// those of the game.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HudFiles {
    pub full: String,
    pub minimal: String,
    /// A picture both use besides the game's.
    pub picture: String,
    /// The vehicle's own controls on them by their number (`HUDControlID`), from 500 on.
    pub controls: Vec<(u32, String)>,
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
    pub joint: Joint,
    /// The player joins it by hand; otherwise it joins on contact.
    pub manual: bool,
}

/// The slack and the spring between two joined vehicles, by the distance between their pivots.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Joint {
    /// Metres.
    pub min: f32,
    pub max: f32,
    /// Where the spring pulls to, metres.
    pub target: f32,
    /// kN/m; 0 for no spring, and then no damping either.
    pub spring: f32,
    /// kN·s/m.
    pub damping: f32,
    /// What it breaks at, kN.
    pub max_force: f32,
}

/// A coupling (`cCouplingTypeBlueprint`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CouplingBlueprint {
    /// The model drawn while nothing is joined to it. Empty if none.
    pub uncoupled: String,
    pub connections: Vec<CouplingConnection>,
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
    /// The first `PivotOffset` entry's `VerticalOffset`: metres above the rails that the body
    /// rolls about.
    pub pivot_height: f32,
    /// `SuspensionStiffness` and `SuspensionDamping`, per unit of mass.
    pub suspension: [f32; 2],
    /// `Powered`: the engine drives this bogie.
    pub powered: bool,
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

/// Where a seated person looks from, in a cab or passenger camera file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CabCamera {
    /// In the order the Right arrow goes round them: the seat, the window (`HasWindowCamera`),
    /// then the extra positions (`TimelineEntry`). Never empty when read from a file.
    pub viewpoints: Vec<Viewpoint>,
    pub sway: Sway,
}

/// The springs the head hangs on, for its sideways, up and forwards directions
/// (`Spring?Coefficient`, `Damping?Coefficient`: kN/m and kN·s/m). All zero holds it still.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sway {
    pub spring: [f32; 3],
    pub damping: [f32; 3],
}

/// Somewhere a head can be, with the way it looks at first and its limits.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Viewpoint {
    /// Metres from the middle of the vehicle: X right, Y up, Z forwards.
    pub offset: [f32; 3],
    /// The way it looks at first, in the same axes.
    pub direction: [f32; 3],
    /// How far the head turns, radians: sideways and up or down.
    pub turn: [f32; 2],
    /// The least and the most of the base field of view the lens shows.
    pub fov: [f32; 2],
    /// Whether the head glides, rather than jumps, when it comes here and when it leaves,
    /// going Right; the other way round going Left (`TransitionIn`, `TransitionOut`).
    pub glides: [bool; 2],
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

/// From where a vehicle's own model is drawn (`ViewType`; spec: camera-input.md, "What is drawn
/// from inside").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BodyView {
    /// Only with the camera outside the vehicle; also without the field.
    #[default]
    External,
    /// Only with the camera inside.
    Internal,
    All,
}

impl BodyView {
    fn read(vehicle: View) -> Self {
        let render = vehicle.find("RenderComponent");
        match render.and_then(|render| render.find_text("ViewType")) {
            Some("AllViews") => Self::All,
            Some("InternalView") => Self::Internal,
            _ => Self::External,
        }
    }

    /// Whether the model is drawn with the camera inside the vehicle or outside it.
    pub fn drawn(self, inside: bool) -> bool {
        match self {
            Self::External => !inside,
            Self::Internal => inside,
            Self::All => true,
        }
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
                name: vehicle.find_text("Name").unwrap_or_default().to_owned(),
                engine: vehicle.class() == "cEngineBlueprint",
                scripted_emitters: body.find_text("ScriptDrivenParticles") == Some("eTrue"),
                mass: body.f32("Mass")?,
                drag: body.f32("DragCoefficient")?,
                rolling_friction: body.f32("RollingFrictionCoefficient")?,
                comfortable: body.find_f32("MaxComfortableAcceleration").unwrap_or(0.0),
                geometry: vehicle
                    .find("RenderComponent")
                    .and_then(|render| render.find_text("GeometryID"))
                    .unwrap_or_default()
                    .to_owned(),
                body_view: BodyView::read(vehicle),
                front_pivot: body.find_f32("FrontPivotX").unwrap_or(0.0),
                back_pivot: body.find_f32("BackPivotX").unwrap_or(0.0),
                front_pivot_y: body.find_f32("FrontPivotY").unwrap_or(0.0),
                back_pivot_y: body.find_f32("BackPivotY").unwrap_or(0.0),
                collision_centre: body.find_f32("CollisionCentreY").unwrap_or(0.0),
                collision_centre_x: body.find_f32("CollisionCentreX").unwrap_or(0.0),
                collision_width: body.find_f32("CollisionWidth").unwrap_or(0.0),
                collision_height: body.find_f32("CollisionHeight").unwrap_or(0.0),
                ease_of_derailment: body.find_f32("EaseOfDerailment").unwrap_or(0.4375),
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
                hud: vehicle
                    .find("ControlContainerComponent")
                    .map(read_hud)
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
                cabs: match vehicle
                    .find("ControlContainerComponent")
                    .and_then(|container| container.find("InteriorInterface"))
                    .and_then(|interior| interior.find_text("NumberOfCabs"))
                {
                    Some("eDoubleCab") => 2,
                    Some("eNoCab") => 0,
                    _ => 1,
                },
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
                coupling_audio: body
                    .find_text("CouplingAudioControlName")
                    .unwrap_or_default()
                    .to_owned(),
                body_node: body
                    .find_text("AnimatedBodyNodeName")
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

/// The diesel an engine burns.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FuelUse {
    /// Kilograms an hour with its first power unit at `rpm[1]`, and at `rpm[0]`.
    pub most: f32,
    pub least: f32,
    /// Idling and at full power.
    pub rpm: [f32; 2],
}

impl FuelUse {
    /// Kilograms an hour with the engine this far from idling to full power.
    pub fn at(&self, share: f32) -> f32 {
        self.least + (self.most - self.least) * share.max(0.0)
    }
}

/// A power unit of a diesel engine, as far as its speed goes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PowerUnit {
    pub idle_rpm: f32,
    pub max_rpm: f32,
    /// `MaxRpmChangePerSecond`.
    pub rpm_rate: f32,
    /// `ActivationSpeed`, mph: slower than this it is off.
    pub activation_speed: f32,
}

impl PowerUnit {
    /// How fast it is to turn, giving this share of its power, in an engine going `speed` m/s.
    pub fn aim(&self, share: f32, speed: f32) -> f32 {
        if speed < self.activation_speed * 0.447_04 {
            return 0.0;
        }
        self.idle_rpm + (self.max_rpm - self.idle_rpm) * share
    }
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
    /// The gearbox changes gear by itself, so there is no lever for it.
    pub automatic: bool,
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
    /// The blueprint is of a vacuum brake class; `EquipmentType` does not always agree.
    pub is_vacuum: bool,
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
    pub fuel: FuelUse,
    /// `MaxCurrent`, amperes.
    pub max_current: f32,
    /// `MaxPower`, horsepower.
    pub max_power: f32,
    /// `TractiveEffortVThrottle`, kN against percent throttle, where it holds down the current
    /// shown (no `HasThyristorControl`); empty for none. Same form as a traction curve.
    pub current_limit: String,
    pub power_units: Vec<PowerUnit>,
    pub air_system: Option<AirSystemBlueprint>,
    /// The engine simulation's Lua script, same form as [`VehicleBlueprint::script`].
    pub script: Option<String>,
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
mod coupling_tests;
#[cfg(test)]
mod tests;
