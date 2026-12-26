//! Scenarios: the consists, drivers, instructions and saved state a scenario starts with.
//!
//! This file holds the types. `read` turns scenario files into them.

use std::path::PathBuf;

use crate::network::read_property;
use crate::route::{load, read_products};
use crate::types::BlueprintSet;
use crate::view::{View, read, read_records};
use crate::{BlueprintId, Direction, Entity, Error, Guid, LocalisedText, Property};

mod read;
pub use read::{read_consists, read_junction_saves, read_network_changes};

/// Everything a scenario sets up at its start, but for [extra objects](Self::scenery).
#[derive(Debug, Clone)]
pub struct Scenario {
    pub(crate) folder: PathBuf,
    pub properties: ScenarioProperties,
    pub consists: Vec<Consist>,
    pub junctions: Vec<JunctionSave>,
    pub network: NetworkChanges,
}

impl Scenario {
    /// Opens a scenario's folder. Files other than the properties may be absent.
    pub fn open(folder: impl Into<PathBuf>) -> Result<Self, Error> {
        let folder = folder.into();
        Ok(Self {
            properties: load(&folder, "ScenarioProperties", ScenarioProperties::read)?
                .ok_or_else(|| Error::NoFile("ScenarioProperties").in_file(&folder))?,
            consists: load(&folder, "Scenario", read_consists)?.unwrap_or_default(),
            junctions: load(&folder, "InitialSave", read_junction_saves)?.unwrap_or_default(),
            network: load(&folder, "ScenarioNetworkProperties", read_network_changes)?
                .unwrap_or_default(),
            folder,
        })
    }
}

impl Scenario {
    /// The player's train, if the scenario has placed one on the track.
    pub fn player(&self) -> Option<&Consist> {
        self.consists.iter().find(|consist| {
            consist.driver.as_ref().is_some_and(|driver| driver.player)
                && !consist.vehicles.is_empty()
                && consist.front.is_some_and(|front| !front.ribbon.is_null())
        })
    }
}

/// What `ScenarioProperties.xml` says.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScenarioProperties {
    pub id: Guid,
    pub name: LocalisedText,
    pub description: LocalisedText,
    pub briefing: LocalisedText,
    pub start_location: LocalisedText,
    /// Such as `eCareerScenarioClass`.
    pub class: String,
    /// Seconds since midnight.
    pub start_time: f32,
    pub duration_minutes: i32,
    pub date: Date,
    /// Such as `SEASON_SUMMER`.
    pub season: String,
    pub weather: Option<BlueprintId>,
    /// The event chains scripts can start.
    pub weather_extension: Option<BlueprintId>,
    pub rating: i32,
    /// Such as `LOCO_CLASS_DIESEL`.
    pub engine_class: String,
    /// Its Workshop tags, with commas between them.
    pub tags: String,
    pub trains: Vec<ListedTrain>,
    /// The products whose files the scenario uses.
    pub products: Vec<BlueprintSet>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Date {
    pub year: i32,
    pub month: i32,
    pub day: i32,
}

/// A train as shown in the menu.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedTrain {
    pub service: LocalisedText,
    pub engine_name: LocalisedText,
    pub engine: Option<BlueprintId>,
    pub start_location: LocalisedText,
    pub player: bool,
}

/// A train, or vehicles standing on their own. Some have no vehicles at all.
#[derive(Debug, Clone, PartialEq)]
pub struct Consist {
    pub vehicles: Vec<Vehicle>,
    pub front: Option<Follower>,
    pub rear: Option<Follower>,
    pub driver: Option<Driver>,
    pub direction: Direction,
    /// Which of the engines in `vehicles` is driven, from 0: see
    /// [`driven_vehicle`](Self::driven_vehicle).
    pub driver_engine: Option<usize>,
    /// The portal the train comes out of, or empty.
    pub portal: String,
}

impl Consist {
    /// Index into `vehicles` of the one the driver is in.
    pub fn driven_vehicle(&self) -> Option<usize> {
        let engines = self.vehicles.iter().enumerate();
        engines
            .filter(|(_, vehicle)| vehicle.kind == VehicleKind::Engine)
            .nth(self.driver_engine?)
            .map(|(index, _)| index)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Vehicle {
    pub entity: Entity,
    pub kind: VehicleKind,
    /// The running number, with any other choices about its looks.
    pub number: String,
    pub flipped: bool,
    /// Tonnes.
    pub mass: f32,
    pub speed: f32,
    pub followers: Vec<Follower>,
    pub loaded: bool,
    /// How full each of its cargoes is.
    pub cargo: Vec<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VehicleKind {
    Engine,
    Wagon,
    Tender { coal: f32, water: f32 },
}

/// A point that moves along the track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Follower {
    /// Null when not on the track.
    pub ribbon: Guid,
    /// Metres along the ribbon.
    pub at: f32,
    pub direction: Direction,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Driver {
    pub service: LocalisedText,
    pub player: bool,
    /// Seconds since midnight.
    pub start_time: f32,
    pub start_speed: f32,
    pub end_speed: f32,
    pub service_class: i32,
    /// The numbers of the vehicles the train starts with.
    pub vehicles: Vec<String>,
    pub destination: Option<Target>,
    pub instructions: Vec<Instruction>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Instruction {
    pub kind: InstructionKind,
    pub targets: Vec<Target>,
    /// What the player is told to do.
    pub text: LocalisedText,
    pub success_text: LocalisedText,
    pub failure_text: LocalisedText,
    /// Passed to the scenario script.
    pub success_event: String,
    pub failure_event: String,
    pub delay_seconds: i32,
    /// The targets of a coupling job are to be done one after another (`OperationOrder`).
    pub in_order: bool,
    pub active: bool,
    /// Seconds since midnight. 0 if not set.
    pub arrive: i32,
    pub depart: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InstructionKind {
    StopAt,
    PickUpPassengers,
    PickUpFuelOrFreight,
    ConsistOperations,
    Trigger { start_time: f32 },
}

/// A place an instruction names.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Target {
    pub name: String,
    /// The marker, platform or siding.
    pub entity: String,
    pub timetabled: bool,
    /// Pass it without stopping.
    pub waypoint: bool,
    /// Percent.
    pub performance: i32,
    pub min_speed: i32,
    // ASSUMPTION(Q07): both in seconds.
    /// How long to stay.
    pub duration: i32,
    pub due: f32,
    /// `Default`, or the coupling job: `AddToBack`, `DropOffRailVehicle` or `Marshall`.
    pub operation: String,
    /// The numbers of the vehicles the job is about.
    pub vehicles: Vec<String>,
    /// The vehicles must stand in the order listed (`TrainOrder`).
    pub train_order: bool,
    /// What to call those vehicles, if anything (`GroupName`).
    pub group: LocalisedText,
    /// Tell their numbers too when they are called `group`.
    pub group_numbers: bool,
    /// Left out of the list of tasks.
    pub hidden: bool,
    /// Freight is picked up here, not dropped off.
    pub picking_up: bool,
}

/// The state of a junction at the start, found by its place.
#[derive(Debug, Clone, PartialEq)]
pub struct JunctionSave {
    /// Metres from the route's origin.
    pub position: [f32; 3],
    pub state: SavedState,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SavedState {
    Points {
        state: String,
        /// The state it was in before. Same as `state` for plain turnouts.
        from: String,
    },
    Turntable {
        rotation: f32,
        flipped: bool,
    },
    Traverser {
        offset: f32,
        flipped: bool,
    },
}

/// What a scenario changes on the track. All keyed by ribbon.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NetworkChanges {
    pub added: Vec<(Guid, Property)>,
    /// The ribbon's speed limits, electrification and other plain values become these.
    pub replaced: Vec<(Guid, Vec<Property>)>,
    /// Where a player or the game puts a train on the track.
    pub spawn_points: Vec<SpawnPoint>,
}

/// A place on the track where a consist can be put.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnPoint {
    pub ribbon: Guid,
    /// Metres along the ribbon.
    pub at: f32,
    pub direction: Direction,
    /// The name a menu shows, or the entity's own name if it has none.
    pub name: String,
    /// `eSpawnPointOffsetFront`, `...Middle` or `...Back`: which part of the consist stands at `at`.
    pub offset: String,
    pub overhead: bool,
    pub third_rail: bool,
    pub fourth_rail: bool,
    /// Metres; 0 for no limit.
    pub max_length: f32,
    /// Friendly names of where trains from here may go.
    pub destinations: Vec<String>,
}

impl SpawnPoint {
    /// Metres the front of a train `length` metres long stands ahead of the point, the way
    /// `direction` faces: none for `Front`, all of it for `Back`, half for `Middle`.
    /// (`Network::eSpawnPointOffset`: Back 0, Front 1, Middle 2; table at 0x18167B548.)
    pub fn front_ahead(&self, length: f32) -> f32 {
        match self.offset.strip_prefix("eSpawnPointOffset") {
            Some("Back") => length,
            // ASSUMPTION(Q100): the middle of the train stands on the point.
            Some("Middle") => length / 2.0,
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests;
