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
mod crossing;
mod error;
mod follow;
mod ground;
mod input_mapper;
mod junction;
mod map_blueprint;
mod network;
mod path;
mod route;
mod scenario;
mod signal;
mod silver;
mod sky;
#[cfg(test)]
mod testing;
mod tile;
mod track_rules;
mod types;
mod vehicle;
mod view;
mod weather;

mod lan;
pub use animations::{
    AnimStyle, CabAnimation, ControlReference, ExteriorAnimation, NamedAnimation,
    VehicleAnimations, VisibilityObject,
};
pub use blueprint::{
    Child, Clock, FlareSpec, JunctionProperties, LensGhost, LightShape, LightSpec, ObjectBlueprint,
    SectionBlueprint, SoundBlueprint, SoundPlace, TrackSoundBlueprint, read_sound_blueprint,
};
pub use cab::{CabElement, Movement};
pub use consist_blueprint::{ConsistBlueprint, ConsistEntry};
pub use crossing::CrossingBlueprint;
pub use error::Error;
pub use follow::{TrackFollower, TrackGraph};
pub use ground::{CellLayer, GroundCells, GroundStyle, GroundTexture, HeightGrid};
pub use input_mapper::{Action, InputMapper, MapEntry, Modifiers};
pub use junction::{
    Blade, CheckRail, Crossing, DoubleSlip, GuardRules, Overlap, RailLeg, SingleSlip, Switch,
    ThreeWay, Timber, TimberRules, TrackLine, overlaps,
};
pub use lan::read_strings;
pub use map_blueprint::{Cargo, MapBlueprint, MapSize, MapSprite};
pub use network::{
    Connection, Curve, CurveShape, End, HeightPoint, Junction, Network, Node, Property,
    PropertyKind, Ribbon, read_curve_tile, read_network,
};
pub use path::{
    CurvePoint, Dropper, PathPoint, WireKind, curvature_at, height_at, path_points, path_points_of,
    point_at, signed_curvature_at,
};
pub use route::{Layer, Route, RouteProperties};
pub use scenario::{
    Consist, Date, Driver, Follower, Instruction, InstructionKind, JunctionSave, ListedTrain,
    NetworkChanges, SavedState, Scenario, ScenarioProperties, SpawnPoint, Target, Vehicle,
    VehicleKind, read_consists, read_junction_saves, read_network_changes,
};
pub use signal::{LinkData, SignalBlueprint, SignalData, signal_name};
pub use silver::{CloudLayer, CloudType, precipitation_target};
pub use sky::{Rgb, SkyBlueprint, SkyBody, SkyColours};
pub use tile::{GroundLayer, GroundMix, Terrain, read_ground_mix, read_scenery, read_terrain};
pub use track_rules::TrackRules;
pub use types::{
    BlueprintId, BlueprintSet, Direction, Entity, Guid, LocalisedText, Placement, Position,
    SavedLight, TILE_SIZE,
};
pub use vehicle::{
    AirBrakeBlueprint, AirSystemBlueprint, Axle, Bogie, BogieBlueprint, BrakeBlueprints,
    BrakeControlBlueprint, CabCamera, CouplingBlueprint, CouplingConnection, CouplingEnd,
    CouplingPivot, DistributorBlueprint, DynamicBrakeBlueprint, EngineSimBlueprint, HeadOutCamera,
    Traction, VehicleBlueprint, Viewpoint, read_curve, read_numbering_list,
};
pub use weather::{
    CLEAR, EventChain, Fog, LoopMode, OVERCAST, PRECIPITATION_HAIL, PRECIPITATION_RAIN,
    PRECIPITATION_SLEET, PRECIPITATION_SNOW, RAIN, STORM, SilverLiningTransition, SilverLiningType,
    SilverLiningWeather, WeatherBlueprint, WeatherEvent, WeatherExtension, WeatherPattern,
    WeatherType,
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
