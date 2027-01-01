# SilverLining (statically linked atmosphere library) and its use by TSC

Status: draft (whole library read in IDA, 2027-01-01; no capture)
Related: [silverlining-sky](silverlining-sky.md) (colours, sky, sun, moon, stars), [silverlining-clouds](silverlining-clouds.md) (clouds, their shadows), [environment](environment.md) ("SilverLining weather" rules 9, 10, 23–26 and "SilverLining colours and lights").
Evidence: IDA (`GameManagerVC64.dll`, image base `0x180000000`), `data/SilverLining/SilverLining.config`,
the `SL_*` weather blueprints of `Kuju/RailSimulatorCore/Weather`. No capture.

Labels: **CONFIRMED** (read in code or data), **SUPPORTED** (several indirect observations),
**HYPOTHESIS**, **UNKNOWN**. Only CONFIRMED items are implementation requirements.

## Architecture
- CONFIRMED: the library is linked into `GameManagerVC64.dll`; only its DirectX 9 drawing calls are in a DLL of their own (`SilverLiningDirectX9-MT-DLL.dll`). Its classes (`SilverLining::Atmosphere`,
  `Sky`, `CloudLayer`, `Camera`, `WindVolume`, `LocalTime`, `ResourceLoader`, `AtmosphericConditions`) appear in the
  IDB with partial names. Resources are loaded from `data\SilverLining\` (`cSilverLiningWeather::Initialise`).
- CONFIRMED: only `cSilverLiningWeather` (a member of `cWeatherController`, at +0x3D8 of it) talks to the library. Legacy weather,
  the sky blueprint and the lights never do. The weather controller reads four values from it: precipitation density,
  type, wind speed, wind direction; the light manager takes the cloud shadow picture through it; and `cTimeOfDay::UpdateLighting` asks for sun, moon and ambient colours and directions.
- CONFIRMED: `cSilverLiningWeather` also has two render passes (`cDepthPass`, `cObjectPass`, `vf1` at `0x180a29720`, `0x180a2a880`)
  and a draw hook (`vf1` `0x180a2ad90`, which draws the sky through the library when the object is active and the graphics
  engine's flag allows it).
- Split: TSC does the weather timetable (blueprints, transitions, which type is current), precipitation ramp, wind blend, the
  constant cloud darkening 0.5 (`GetColourDarkening` returns the constant at `0x18120F8A4` = 0.5) and the time-zone choice. The library does
  the ephemeris, atmosphere colours, sky and cloud drawing.

## Initialisation
| Step | Function | Finding |
|---|---|---|
| 1 | `cSilverLiningWeather::Initialise` `0x180a2acc0` | CONFIRMED: creates the library for DirectX 9 with `data\SilverLining\`, left-handed; up = (0, 1, 0), right = (1, 0, 0), which makes the library's own ground axes east and **south**; then lets its clock run (`EnableTimePassage`), with a **relight every 20000 ms** of real time. |
| 2 | `cSilverLiningWeather::SetBlueprint` `0x180a2b980` | CONFIRMED: clears the library's layers, reads `SilverLining.config` (and `SilverLining.override`) again, sets the visibility of the conditions object (+0x10) to 20000 m, stores the blueprint, makes one library cloud layer per `cSLCloudLayer` of every weather type (`CreateCloudLayer` `0x180a2dca0`), and keeps their handles per type (vector of 24-byte vectors at +0xB0). Current type index (+0xC8) = −1. |
| 3 | `SilverLining::Sky::ComputeSun` `0x181093870` | CONFIRMED: works out the sun's light; on the way reads the sky's tuning keys by name (`sunset-X-boost`, `twilight-chromaticity-x`, `sun-transmission-scale`, `solar-altitude-offset`, …) from the loaded `SilverLining.config`. |
| 4 | `cSilverLiningWeather::SetUpTimeAndPlace` `0x180a2c8e0` | see environment rule 26. |
- CONFIRMED: `data/SilverLining/SilverLining.config` (70 KB, commented, 499 live lines) is the library's whole tuning set. Examples: `sun-luminance-scale 1.0`,
  `moon-luminance-scale 0.25`, `moon-transmission-scale 0.4`, `atmosphere-scale-height-meters 8435`, `atmosphere-ozone-mass 0.35`,
  `atmosphere-water-vapor-mass 2.5`, `sky-box-gamma-preetham 2.2`, `twilight-scale 0.1`, `cloud-atlas-texture-name CloudAtlas.tga`.
  Any model of the library has to start from these values.
- Relight (CONFIRMED, `ThreadContext::NeedsRelight`): due when forced, or when more than 20 s have gone since the last. Between, the sky's colours and the light on the clouds stay. The library's clock itself runs on with real time.

## Data structures
`cSilverLiningWeather` (offsets in the object; CONFIRMED unless marked)
| Offset | Field |
|---|---|
| +0x30 | library `Atmosphere*` (null = inactive: colours then 1,1,1) |
| +0x38 | flag set when no location event covers the camera (see below) — SUPPORTED |
| +0x3C | precipitation type target (weather controller numbering) |
| +0x40 | precipitation strength target (0–1) |
| +0x44 | precipitation density now (what `GetPrecipitationDensity` returns) |
| +0x60 | time of day (s) the transitions were last measured against |
| +0x68, +0x6C, +0x70 | blend elapsed (s), blend length (s), blend active |
| +0x74..+0x80 | wind at the blend start: direction, speed, min and max altitude |
| +0x88..+0x98 | wind now (same four, written each frame) |
| +0xA0 | blueprint (smart pointer) |
| +0xB0 | per-type vector of library layer handles (24 bytes each) |
| +0xC8 | current weather type index, −1 = none |
| +0x28 | `TerrainShadows` is not `eFalse` |
| +0x4C | fog colour (4 floats), what `GetDistantFogColour` returns |
| +0x5C | drawing allowed |
| +0xD0, +0xD8 | cloud shadow picture; matrix from the world to it (4 × 4 floats) |

`cSilverLiningWeatherBlueprint` fields: `WeatherType` list at +0x98 (56-byte records), `WeatherTransition` list at +0xB0 (16-byte records:
name, time min, transition min); `FogOverrideEnabled` +0xD0, `FogColour` +0xD4 (4 floats), `FogEnd` +0xE4.
`cSLCloudLayer` record (80 bytes): +0 `IsInfinite` (1 = infinite), +8 longitude and latitude, +0x18 `BaseAltitude`, +0x1C width, +0x20 length, +0x24 `RelativeToCameraAltitude`, +0x28 thickness, +0x2C density, +0x30 alpha,
+0x34 cloud type enum, +0x38 spin (degrees/s), +0x3C growth, +0x40 first growth steps, +0x44 precipitation type enum, +0x48 `PrecipitationRate`.
File fields (all in the `SL_*` files): `IsInfinite`, `Longitude`, `Latitude`, `BaseAltitude`, `BaseWidth`, `BaseLength`,
`RelativeToCameraAltitude`, `Thickness`, `Density`, `Alpha`, `CloudType`, `VoxelSpinRate`, `EnableGrowth`,
`InitialGrowthIterations`, `PrecipitationType`, `PrecipitationRate`. The type has `WindDirection`, `WindSpeed`, `WindMinAltitude`,
`WindMaxAltitude`, `CloudLayer`s, `CrepuscularEffect`.

Enum tables (CONFIRMED, game data):
- `CloudType` file order: `eCirrocumulus` 0, `eCirrusFibratus` 1, `eStratus` 2, `eCumulusMediocris` 3, `eCumulusCongestus` 4,
  `eCumulonimbusCappilatus` 5, `eStratocumulus` 6. Given to the library as 0, 2, 3, 4, 5, 7, 8 (table `0x181658278`): cirrocumulus, cirrus, stratus,
  cumulus mediocris, cumulus congestus, cumulonimbus, stratocumulus (`CloudLayerFactory::Create` `0x18107BA40`).
- `PrecipitationType` file order: `eNone` 0, `eRain` 1, `eDrySnow` 2, `eWetSnow` 3, `eSleet` 4. To the library: identity (table `0x181658248`).
  To the weather controller: 0, 0, 3, 3, 1 (table `0x181658260`): rain → 0, both snows → 3, sleet → 1.

## Function reference
| Function | Address | Finding |
|---|---|---|
| `cSilverLiningWeather::CreateCloudLayer` | `0x180a2dca0` | CONFIRMED. Builds a library layer from a record: type from the table, position (infinite layers have none; others take the layer's longitude and latitude, converted to a position through the terrain), base altitude, width and length, thickness, density, precipitation type, and `IsInfinite`. `Alpha` goes to layer +0x10. Infinite layers get a width and length by type, not the file's (silverlining-clouds.md "Layers"). |
| `cSilverLiningWeather::SetWeatherType` | `0x180a2cd80` | CONFIRMED. Clamps the index to the type count; if it differs from the current: stores blend length (s), zeroes elapsed, marks blend active, copies the wind now to the blend start; zeroes the precipitation target and picks the new one (rule below); fades the old layers to alpha 0 and the new ones to 1 over `length × 1000` ms (`FadeCloudLayers` `0x180a2df90`). |
| `cSilverLiningWeather::UpdateTransitions` | `0x180a2d250` | CONFIRMED (rule 24 of environment). Blend length = transition's `TransitionTime` × 60 s. |
| `cSilverLiningWeather::Update` | `0x180a2ae00` | CONFIRMED. Runs the transitions; while a blend is active moves its elapsed by the frame step and sets wind = start + (target − start) × elapsed/length (all four values linearly; target from the type's file entry, or +0x88.. when none), pushes it to the library as a wind volume; resets the library's clock when 120 s from the game's; calls the library's per-frame update; then the precipitation ramp below. |
| `GetPrecipitationDensity`, `GetPrecipitationType`, `GetPrecipitationSpeed`, `GetColourDarkening` | `0x180a2b940`, `…960`, `…950`, `…970` | CONFIRMED: +0x44, +0x3C, constant 1, constant 0.5. |
| `GetSunColour`, `GetMoonColour`, `GetAmbientColour` | `0x180a2c700`, `0x180a2c830`, `0x180a2c5a0` | CONFIRMED: library colour (r, g, b), alpha 1; (1,1,1,1) when there is no library object. |
| `SilverLining::Atmosphere::GetSunColor` | `0x18106e9e0` | CONFIRMED: reads the sky's cached sun colour (doubles at sky +0x608, scaled by sky +0xD20, through the library's colour-space object, then clamped), then, if the camera is higher than the atmosphere (+0x20, 100 km), blends it through `0x18106f570` towards the light in space (by the camera's height above the atmosphere; no effect of clouds). Clouds act earlier: see "Overcast". The ambient colour is the sky's cached value at +0x5E8, same clamp. |
| `SilverLining::Sky::UpdateEphemeris` | `0x1810900d0` | CONFIRMED: when time or place changed, recomputes Julian centuries, sun and moon positions (`ComputeSunPosition` `0x18108f7f0`, `ComputeMoonPosition` `0x18108ea20`: low-precision series, moon distance 384400 km), and the sky's cube faces. |

Precipitation selection (`SetWeatherType`, CONFIRMED): over the new type's layers in order, each layer with a precipitation type other than none has
strength = min(1, rate/30) (negative rate counts as 0). It replaces the best so far when its strength is larger, **or** when the best so far is not rain and this layer is rain.
Type is mapped by the weather controller table above.

Precipitation ramp (`Update`, CONFIRMED): the target is the type's strength while the camera is inside one of the current
type's layers (precipitating or not) and not covered by a location event; otherwise 0. The camera position given to the test
is (x, y, z + `FarOriginTile.z × 1024`): the offset is on the horizontal z, none on x or the height. The amount (+0x44) moves
towards the target by the frame step per second, one unit per second, and never overshoots.
- Step (CONFIRMED): real frame time, `min(QueryPerformanceCounter delta, 1/15)` s (`iTimeModule` slot 10, `cTimeModule`
  field +0x18; raw delta at +0x1C), with no time scale. The wind blend's elapsed time (+0x68) uses the same step.
  `SetWeatherType` calls `Update` with 0. Whether `Update` runs while paused is UNKNOWN.
- Inside test: all shipped layers are infinite (`IsInfinite=eTrue`) and every precipitating one is stratus. For those there
  is no horizontal test: the layer must be enabled and the camera lower than the layer's base, with no lower bound.
- **Base height** (CONFIRMED, `cDepthPass::vf1`): each frame every layer with `RelativeToCameraAltitude` gets base = camera height + `BaseAltitude`.
  All shipped layers have it, so they always stay as far above the camera and the camera is always below them. Without it the height is the world's.
- Other layer types need altitude below the base plus the thickness, and the camera inside the footprint of the layer and
  of one cloud; no shipped precipitating layer is one.
- Class numbers of the factory (0x18107BA40): 0 cirrocumulus, 2 cirrus, 3 stratus, 4 cumulus mediocris, 5 cumulus
  congestus, 7 cumulonimbus, 8 stratocumulus.

## Weather simulation (what the engine reproduces)
CONFIRMED and implemented (`crates/environment/src/weather.rs`, `crates/world/src/silver.rs`):
1. Type switching by transition (rule 24), wind linear over the transition.
2. Precipitation target chosen at the transition **start** by the rule above, then a one-unit-per-second ramp. (Earlier engine versions blended it over `TransitionTime`; that was wrong.)
3. Darkening constant 0.5; speed constant 1.
4. The blueprint's cloud layers, wind altitude range, crepuscular effect, time-zone and audio override and near-clip adjustment are parsed and kept. The layers are drawn and the time zone is used; rays, audio override and near-clip adjustment are not.

## Cloud motion
CONFIRMED in code (static reading, 2026-12-30), not compared with the running game:
- `Update` hands the library one wind volume (`0x181067dc0`): the type's `WindMinAltitude`, `WindMaxAltitude`, `WindSpeed` and
  `WindDirection` as they are, only blended. The library converts the direction from degrees.
- The wind at an altitude (`0x1810671d0`) is that of the first volume with min ≤ altitude < max, else 0.
- Once per library update (`0x181070ea0`, call at `0x181070fa8`) every layer is moved in a straight line (`0x181066c90`):
  distance = (wind at the layer's base altitude + the layer's own velocity) · dt, with dt the milliseconds since the last update · 0.001.
  The library's unit is the metre, so `WindSpeed` is in **metres a second**, and a layer h metres up goes by overhead at v / h radians a second.
- **Direction** (CHECKED with the `tsc-oracle`, moving a layer: 25 m/s from 67° moves it −23.01 m in x and −9.77 m in z in a second): in the game's axes (x east, z north) the clouds go to
  (−sin(direction), −cos(direction)). So `WindDirection` is the compass direction the wind comes **from**. An earlier version of this spec had +cos in z, without the change of the library's south axis to north.
  Legacy clouds go to (+sin, −cos).
- Infinite cirrus and cirrocumulus layers do not visibly move (`CreateCloudLayer` clears layer +0x51 for them).
- The core files have winds of 2 to 25; the legacy `RW_*` files 0 to 3.5, mostly 0 or 0.3.

## Rain, sleet and snow
CONFIRMED in code (`SilverLining::Rain`, `Sleet`, `Snow`: `vf1` rates `0x1810c5e50`, `0x1810cc2c0`, `0x1810c8dd0`; `vf2` drawing `0x1810c4600`,
`0x1810caf20`, `0x1810c7c70`), with the numbers of `data/SilverLining/SilverLining.config`; not compared with the running game.
- Each falls at the rate R of the last layer seen with it (× its fade, at most 30 mm/h; see "Fog"), not by the ramped amount.
- They are in a shell between 5 and 20 m from the camera: `CreateCloudLayer` passes these two in place of the config's radii, and has depth
  tested, whatever `…-use-depth-buffer` says. One that leaves it is put at a random place in it, moved on by the camera's last step.
- Step: the frame's time, kept between 1/60 and 0.05 s (`precip-min-dt`, `precip-max-dt`).
- Wind goes (sin φ, −cos φ) in the game's (x, z): CONFIRMED in code, through the same change of axes as the clouds, but with the other sign in x, so rain is not blown the way the clouds go. Drops take 0.2 of it, flakes 0.05 · d.

| | Rain | Sleet | Snow |
|---|---|---|---|
| Sizes d, mm | 1 to 5 by 0.5 | 0.5 to 3 by 0.5 | 1 to 6 by 1 |
| In all | 30000 · R/30 | 50000 · R/30 | 100000 · R/30 |
| Share of a size | ∝ exp(−0.041 · R^−0.21 · d) | the same | ∝ exp(0.1 · d) |
| At most of a size | 1500 | 2000 | 30000 |
| Fall, m/s | (3.778 d)^0.67 | the same | dry 1, wet 2 |
| Width, mm | 3 d | 2 d | 15 d |
| Length | speed · 0.016667 s | speed · 0.01 s | 15 d |
| Alpha | 0.002 d / (fall · 0.016667) · 2 | 0.6 | 1 |

- Drops lie along the way they go, seen from the camera; the camera's own speed does not slant them (`…-streak-camera-coords` no). Flakes stand upright.
- Pictures: `rain/cv<A>_osc<N>.TGA`, A = 0, 20 … 80 by how steeply the camera looks down (the last with cos of the angle between its
  line of sight and straight down above cos(90° − A)), N = 0 to 9 a tenth of the drops each, × `rain/normalized_env_max.txt` (row A, column N);
  `sleet/cv0_osc<N>.TGA`; `snow/Snowflake.TGA` × 0.9.
- Colour: ambient + sun (`precipitation-direct-light` 1), at most 1; no fog of its own.
- `…-minimum-pixels` holds at the camera's near plane only, so it does nothing to see.
- Nothing is drawn while the camera is in a volume that blocks precipitation (environment rule 43) or under water, and the target of the ramp is 0
  (`cObjectPass::vf1` `0x180a2a880`, flag +0x38 from `Update`).

## Rendering
CONFIRMED.
- Sky, sun, moon, stars, lens flare and the colours of all lights: silverlining-sky.md. Clouds and shadows on the ground: silverlining-clouds.md.
- Passes: `cDepthPass` (first: layer heights, cloud shadow picture, fog), `cSilverLiningWeather::vf1` (sky, in the main pass, not while shadow maps are drawn), `cObjectPass` (clouds, rain and snow, flare; after the water's own pass when no cover is over the camera).
- `NearClipAdjustment`, kept to 0–0.8, is the near plane of the library's picture; the far plane is 100000 m.
- `CrepuscularEffect` is the strength of the sun's rays; 0 in every shipped weather. None is drawn then.

## TSC integration
- Which weather runs and the substitute without the library: environment rules 9 and 10. Sound: `Weather_Type` stays 0 with SilverLining.
- Weather controller's SL branch (`cWeatherController::Update`, `0x1809ad6e0`): CONFIRMED that it only takes density, wind speed and precipitation type from the library
  and feeds the five sound controls; it sets no fog itself (the depth pass does, below).
- Fog: CONFIRMED in code: `cSilverLiningWeather::cDepthPass::vf1` (`0x180a29720`, call at `0x180a2a5fb`) calls `cGraphicsEngine::SetFog` each time it draws, with start 0 and
  sky amount 0. The sky blueprint's `FogStart` / `FogEnd` / `FogColour` are never used with SilverLining. End and colour:
  1. `FogOverrideEnabled` (+0xD0) true: `FogEnd` (+0xE4), and `FogColour` (+0xD4) times the library's ambient colour. Only this case also passes the fog on to the clouds.
  2. else, when the library reports fog of its own (`0x18106d320`, values from `0x18106d340`): end = 1 / its density, limited to 1–20000 m, and its colour.
  3. else 20000 m and the library's horizon colour (`Atmosphere::GetHorizonColor` `0x18106d5e0`, silverlining-sky.md "Horizon colour").
  With 20000 m the fog is 5% at 1 km and 10% at 2 km, so ordinary weather shows no visible haze; that agrees with the user's view of the game. `SL_Foggy` (override, 500 m) is foggy.
  The library reports fog of its own when a layer lets something fall over the camera (CONFIRMED in code; `apply-fog-from-cloud-precipitation` and
  `enable-precipitation-visibility-effects` are both `yes`). The layer hands on its rate × its fade (`0x1810764c0`; an infinite layer has no edge fade), at most
  `…-max-intensity` = 30 mm/h. Density = 3.91 / visibility in metres / 1.3, set as the renderer's fog in the sky draw (`0x18106b0d0`) and kept as the reported state:
  - Rain (`0x1810c5e50`): visibility = 11600 m · R^−0.63 · `rain-visibility-multiplier` (1). 15 mm/h (`SL_Raining`): 2106 m, fog end 700 m. 30 (`SL_Stormy`): 1361 m, 453 m.
    Sleet (`0x1810cc2c0`): the same formula.
  - Snow (`0x1810c8dd0`): visibility = 1.3 · k · 100 v / (R / 36000) · 0.01 m, dry k = 0.017 and v = 1 m/s, wet k = 0.072 and v = 2 m/s.
    5 mm/h of dry snow (`SL_Snowing`): 159 m, fog end 53 m.
  - Together (`0x181084800`): the densities of rain, sleet and snow are **added**. There is one object for each of the three (dry and wet snow share one),
    and each layer that is seen sets its density anew (`SilverLining::CloudLayer::vf45` `0x1810764c0`), so of two layers with the same kind the last counts.
    Order: the layers seen (`0x1810a5e80`) sorted by `CloudLayerCompare` (`0x1810d5430`), farthest from the camera in height first: the smaller of the distances
    to the layer's `BaseAltitude` (the per-camera value +0x168) and to its top. So the nearest layer counts, from below the lowest. Those equally far keep the
    order they were made in, which is the file's: all types' layers are made at load. An infinite stratus layer makes this fog wherever the camera is
    (`0x181077540`).
  - Fade (`SilverLining::CloudLayer::vf44` `0x181079c60`): linear over the change; a layer that has faded out is no longer seen.
  - Colour: the library's haze colour (`0x1810a6410`), set in `0x181070af0` from `0x1810963b0`: the sky's colour at the horizon, averaged across the field of view.
    The case without fog (`0x18106d5e0`) uses the same function.

## Overcast
CONFIRMED in code unless marked; not compared with a capture.
- A stratus layer whose density is above `stratus-overcast-threshold` (0.5), seen from below its top, makes the sky overcast (`0x1810b0cd0`):
  blend B = clamp01((top − camera height) / thickness) · fade · density; ambient transmission Ta = density · 0.2; direct Td = density · 0.1
  (`stratus-light-transmission-ambient`, `-direct`). That is `SL_Overcast`, `SL_Raining`, `SL_Stormy` and `SL_Snowing`; `SL_Cloudy` has no stratus.
- The luminances are scaled **before** tone mapping (`0x181093870`): direct · ((1 − B) + B · Td), scattered · ((1 − B) + B · Ta).
- The tone mapper then adapts to the scattered light that is left (`0x181092c90`, `0x1810bf360`, divided by `brightness` 0.7), so the ambient
  colour stays the same. The sun ends up half as strong against it, and is cut to at most 1 by its largest channel (`0x1810925a0`).
- CHECKED with the `tsc-oracle`: under B = 0.9 the sun and ambient colours by day are the same as with a clear sky (values in silverlining-sky.md). So rain does **not** darken the lights by day, and dimming ours
  by 0.1 or 0.2 would be wrong. The library's own overcast sky is bright, unlike the dark dome of the stand-in weather.

## Unknowns
- Whether `cSilverLiningWeather::Update` runs while the game is paused.
- How all of it looks in the game: no picture or capture has been compared.

## Implementation requirements
1. Precipitation of a SilverLining type = the selection rule; changes at the transition's start; amount ramps at 1/s of real frame time (capped at 1/15 s a frame).
2. Wind blends linearly over `TransitionTime` minutes (done in the engine's `silver_lining`).
3. Darkening 0.5, precipitation speed 1.
4. Parse and draw every layer (done for infinite stratus, mediocris, congestus, cirrus and cirrocumulus).
5. Fog from the rules above, not from the sky blueprint (done).
6. Cloud drift and rain wind with the directions above (done).
7. Light, sky and horizon colours from silverlining-sky.md, renewed every 20 s; clouds and ground shadows from silverlining-clouds.md. Done.

## Verification
| Case | Expected (source) | State |
|---|---|---|
| Rain/snow layer pick incl. rain priority | code reading, unit tests in `world::silver` | verified against the reading only |
| Ramp 1/s, transitions | code reading, `environment::weather` test | verified against the reading only |
| Light, sky and horizon colours | game's code run outside the game, two whole days | checked, unit tests in `atmosphere` |
| Cloud number, places, sizes, drift | the same, `SL_Cloudy` | checked, unit tests in `atmosphere` and `environment` |
| Look of sky, clouds, fog | needs a screenshot | unverified |

## IDA references
`cSilverLiningWeather::CreateCloudLayer` `0x180a2dca0`, `SilverLining::Sky::ComputeSun` `0x181093870`, `SilverLining::Camera::UpdateBasis` `0x181074130` (axes),
`SilverLining::AtmosphericConditions::MoveClouds` `0x181066c90`, `GetWindAtAltitude` `0x1810671d0`, `SilverLining::ThreadContext::NeedsRelight` `0x1810821c0`, `cSilverLiningWeather::HasTerrainShadows` `0x180a2c550`,
`SilverLining::Sky::UpdateEphemeris` `0x1810900d0`, `::ComputeSunPosition` `0x18108f7f0`, `::ComputeMoonPosition` `0x18108ea20`.
Tables: `0x181658248`, `0x181658260`, `0x181658278`; cloud enum names `0x1816214c8`; precipitation enum `0x181621590`; blueprint property table `0x181606080`.
