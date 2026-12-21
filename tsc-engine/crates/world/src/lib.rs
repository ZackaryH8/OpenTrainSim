//! Loads routes and scenarios from the game's own files.
//!
//! Specs: `tsc-spec/specs/formats/bin-route.md`, `bin-scenario.md` and `xml-files.md`,
//! and `tsc-spec/specs/terrain.md` and `track.md`.
//!
//! World axes: X east, Y up, Z north, in metres.

mod animations;
mod blueprint;
mod cab;
mod consist_blueprint;
mod error;
mod follow;
mod ground;
mod input_mapper;
mod network;
mod path;
mod route;
mod scenario;
#[cfg(test)]
mod testing;
mod tile;
mod types;
mod vehicle;
mod view;

pub use animations::{
    AnimStyle, CabAnimation, ControlReference, ExteriorAnimation, NamedAnimation,
    VehicleAnimations, VisibilityObject,
};
pub use blueprint::{
    Child, ObjectBlueprint, SectionBlueprint, SoundBlueprint, SoundPlace, TrackSoundBlueprint,
    read_sound_blueprint,
};
pub use cab::{CabElement, Movement};
pub use consist_blueprint::{ConsistBlueprint, ConsistEntry};
pub use error::Error;
pub use follow::{TrackFollower, TrackGraph};
pub use ground::{CellLayer, GroundCells, GroundStyle, GroundTexture, HeightGrid};
pub use input_mapper::{Action, InputMapper, MapEntry, Modifiers};
pub use network::{
    Connection, Curve, CurveShape, End, HeightPoint, Junction, Network, Node, Property,
    PropertyKind, Ribbon, read_curve_tile, read_network,
};
pub use path::{CurvePoint, PathPoint, curvature_at, height_at, path_points, point_at};
pub use route::{Layer, Route, RouteProperties};
pub use scenario::{
    Consist, Date, Driver, Follower, Instruction, InstructionKind, JunctionSave, ListedTrain,
    NetworkChanges, SavedState, Scenario, ScenarioProperties, SpawnPoint, Target, Vehicle,
    VehicleKind, read_consists, read_junction_saves, read_network_changes,
};
pub use tile::{GroundLayer, GroundMix, Terrain, read_ground_mix, read_scenery, read_terrain};
pub use types::{
    BlueprintId, BlueprintSet, Direction, Entity, Guid, LocalisedText, Placement, Position,
    TILE_SIZE,
};
pub use vehicle::{
    AirBrakeBlueprint, AirSystemBlueprint, Axle, Bogie, BogieBlueprint, BrakeBlueprints,
    BrakeControlBlueprint, CabCamera, CouplingBlueprint, CouplingConnection, CouplingEnd,
    CouplingPivot, DistributorBlueprint, DynamicBrakeBlueprint, EngineSimBlueprint, Traction,
    VehicleBlueprint, read_curve, read_numbering_list,
};

/// The game's folder: `RAILWORKS_DIR`, or where Steam puts it on Linux.
pub fn install_dir() -> std::path::PathBuf {
    std::env::var_os("RAILWORKS_DIR").map_or_else(
        || {
            let home = std::env::var_os("HOME").unwrap_or_default();
            std::path::Path::new(&home).join(".local/share/Steam/steamapps/common/RailWorks")
        },
        Into::into,
    )
}
