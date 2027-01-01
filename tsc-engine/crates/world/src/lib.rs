//! Loads routes and scenarios from the game's own files.
//!
//! Specs: `tsc-spec/specs/formats/bin-route.md`, `bin-scenario.md` and `xml-files.md`,
//! and `tsc-spec/specs/terrain.md` and `track.md`.
//!
//! World axes: X east, Y up, Z north, in metres.

mod animations;
mod banking;
mod cargo;
mod install;
pub use install::{
    detect_install_dir, find_game_in, game_language, install_dir, is_game_dir, set_install_dir,
};
mod blueprint;
mod cab;
mod consist_blueprint;
mod crossing;
mod emitter;
mod error;
mod flora;
mod follow;
mod ground;
mod hash;
mod hole;
pub use hash::{IdHasher, IdMap};
pub use hole::{GroundHole, read_holes};
mod input_mapper;
mod junction;
mod map_blueprint;
mod metadata;
mod network;
mod particle_look;
mod passengers;
mod path;
mod planting;
mod platform;
mod projection;
mod random;
mod replacement;
mod route;
mod scenario;
mod shelter;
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
mod water;
mod way;
mod weather;

mod lan;
pub use animations::{
    AnimStyle, CabAnimation, ExteriorAnimation, NamedAnimation, VehicleAnimations,
    VisibilityObject, WiperPair,
};
pub use banking::Cant;
pub use blueprint::{
    Child, Clock, FlareSpec, JunctionProperties, LensGhost, LightShape, LightSpec, ObjectBlueprint,
    SectionBlueprint, SoundBlueprint, SoundPlace, StandingModels, TrackSoundBlueprint,
    read_sound_blueprint,
};
pub use cab::{CabElement, Movement};
pub use cargo::{Cargo, Hold, TransferPoint};
pub use consist_blueprint::{ConsistBlueprint, ConsistEntry};
pub use crossing::CrossingBlueprint;
pub use emitter::{EmitterSpec, ParticleLight};
pub use error::Error;
pub use flora::{Flora, Growth, PATCH, Seedling, growth, templates};
pub use follow::{TrackFollower, TrackGraph};
pub use ground::{CellLayer, GroundCells, GroundStyle, GroundTexture, HeightGrid};
pub use input_mapper::{Action, InputMapper, MapEntry, Modifiers};
pub use junction::{
    Blade, CheckRail, Crossing, DoubleSlip, GuardRules, Overlap, RailLeg, SingleSlip, Switch,
    ThreeWay, Timber, TimberRules, TrackLine, overlaps,
};
pub use lan::read_strings;
pub use map_blueprint::{MapBlueprint, MapSize, MapSprite};
pub use metadata::{GroupMetadata, read_group_metadata};
pub use network::{
    Connection, Curve, CurveShape, End, HeightPoint, Junction, Network, Node, Property,
    PropertyKind, Ribbon, read_curve_tile, read_network,
};
pub use particle_look::ParticleLook;
pub use passengers::{
    CollisionBox, DensityBand, Doorway, Gate, PlatformCharacter, PlatformCharacters,
    PlatformDescriptor, PlatformPeople, PointRow, Solid,
};
pub use path::{
    CurvePoint, Dropper, PathPoint, WireKind, curvature_at, height_at, path_points, path_points_of,
    point_at, signed_curvature_at, spaced_points, stretch,
};
pub use planting::{Plant, Planting, Plants};
pub use platform::{PLATFORM_REACH, crossings, platform_beside};
pub use projection::MapProjection;
pub use replacement::RibbonReplacement;
pub use route::{Layer, Route, RouteProperties};
pub use scenario::{
    CareerRules, Consist, Date, Driver, Follower, Instruction, InstructionKind, JunctionSave,
    ListedTrain, NetworkChanges, Place, RollingStart, SavedControl, SavedState, Scenario,
    ScenarioProperties, Shot, SpawnPoint, Target, Vehicle, VehicleKind, read_consists,
    read_junction_saves, read_network_changes,
};
pub use shelter::{Darkness, OcclusionVolume, read_occlusion_volume};
pub use signal::{LinkData, SignalBlueprint, SignalData, signal_name};
pub use silver::{CloudLayer, CloudType, precipitation_target};
pub use sky::{Rgb, SkyBlueprint, SkyBody, SkyColours, SkySprite};
pub use tile::{GroundLayer, GroundMix, Terrain, read_ground_mix, read_scenery, read_terrain};
pub use track_rules::{GradientUnit, LineType, TrackRules};
pub use types::{
    BlueprintId, BlueprintSet, Direction, Entity, Guid, LocalisedText, NearOrigin, Placement,
    Position, SavedLight, TILE_SIZE,
};
pub use vehicle::{
    AirBrakeBlueprint, AirSystemBlueprint, Axle, BodyView, Bogie, BogieBlueprint, BrakeBlueprints,
    BrakeControlBlueprint, CabCamera, Compatibility, CouplingBlueprint, CouplingConnection,
    CouplingEnd, CouplingPivot, DistributorBlueprint, DynamicBrakeBlueprint, EngineSimBlueprint,
    FuelUse, HeadOutCamera, Joint, PowerUnit, Sway, Traction, VehicleBlueprint, VehicleCard,
    Viewpoint, matching_connection, read_curve, read_numbering_list,
};
pub use water::{Water, WaterBlueprint, WaterLook};
pub use way::{Leg, LineUse, Router, Stop, Traffic, points_along};
pub use weather::{
    CLEAR, EventChain, Fog, LoopMode, OVERCAST, PRECIPITATION_HAIL, PRECIPITATION_RAIN,
    PRECIPITATION_SLEET, PRECIPITATION_SNOW, RAIN, STORM, SilverLiningTransition, SilverLiningType,
    SilverLiningWeather, WeatherBlueprint, WeatherEvent, WeatherExtension, WeatherPattern,
    WeatherType,
};
