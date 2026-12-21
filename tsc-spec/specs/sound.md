# Sound system

Status: draft
Evidence: IDA (`GameManagerVC64.dll`: the `kLoud` library, `cSoundComponent`, `cRailSimSoundSystem`),
622 `.proxyxml` files, 1,555 `.dav` files. Engine: `crates/sound`.

Everything below was read from the code unless a line says **unverified**.

## Pieces
- **Sample** (`.dav`): see formats/dav.md. Up to three buffers: intro `[0,start)`, body
  `[start,end]`, outro `(end,total)`, from the `smpl` chunk's first loop. No loop: one buffer.
- **Sound control file** (`.proxyxml` / `.proxybin`, formats/proxy.md): one `ProxyControl` of
  sounds, curves, modifier chains, instance groups, loops and oneshots.
- **Proxy** (`kLoud::cProxy`): one control file in use for one object, with its own named
  *controllers* and a source (position, velocity, speed, alive).
- **Instance** (`kLoud::cSoundInstance`): one sound playing.
- **Output**: OpenAL. Distance model inverse-distance-clamped, Doppler factor 0.75, speed of
  sound 343.2.

## Controllers
A proxy holds named `(current, previous)` pairs.
- `set` stores current; a controller that did not exist starts with previous 0. `setBoth` stores both
  (initial values). `add` / `sub` change current.
- At the end of an update of an **active** proxy, previous := current for all.
- Built in, set every update (source alive only): `ListenerDistanceSquared` (3D, listener 0, m²),
  `Speed`, `AbsoluteSpeed`.
- Loops and oneshots whose controller does not exist do nothing. A modifier whose controller
  is missing is undefined in the original (it multiplies by an uninitialised value);
  the engine skips it.

## Proxy update
1. Active iff enabled and (source not alive, or `ActivationDistance² > distance²`).
2. Going inactive stops the proxy's loops (graceful stop). Instance groups drop finished instances.
3. While active: every loop, then every oneshot, then previous := current.

## Loops (`cControlledLoop`)
Conditions: 0 ValueInRange, 1 ChangingUp (`cur>prev`), 2 ChangingDown, 3 Changing (`cur!=prev`).
- Play state must allow the current state (below); otherwise a running instance is stopped.
- No instance: InRange starts when `start <= cur <= end`; a changing condition starts when the
  change happens and sets NextTime = now + gate.
- Instance, InRange: stop when `cur` leaves `[start,end]`.
- Instance, changing: still changing resets NextTime = now + gate; not changing stops once
  NextTime <= now.
- `now` is simulation seconds.

## Oneshots (`cTriggeredOneshot`)
Trigger 0 IncreasePast `prev < v <= cur`; 1 DecreasePast `cur <= v < prev`; 2 either;
3/4/5 changing up/down/any, gated: skipped while `now <= NextTime`, and a fire sets
NextTime = now + gate (starts 0). 6 EveryIncreasing: needs `cur>prev`, `b = (trunc(prev/V)+1)·V`,
fires if `b>prev` and `cur>=b`. 7 EveryDecreasing: needs `prev>cur`, `b = (trunc(prev/V)-1)·V`,
fires if `prev>b` and `cur<=b` (so from a non-multiple the nearest multiple below is skipped;
reproduced). 8 both, increasing tested first. Only one sound per update.

## Starting a sound
1. A random sound picks `r = rand(0, Σlikelihood)` and takes the first sample whose running sum
   exceeds `r`, else the last. (Σ as the total is inferred from the field read, not proven.)
2. The sample must be loaded.
3. Group: the loop's or oneshot's own group, else the sound's. Room if `count < max`; otherwise
   RejectNew refuses, StopOldest stops the first, StopNewest the last (value 2 is
   inferred from the pattern).
4. Volume: `VolumeVariation > 0` gives `clamp(base + rand(-var, var), 0, 1)`. Pitch:
   `PitchShiftVariation > 0` gives `max(0, base · 2^rand(-var, var))`.
5. Voice: a free source, else the least important playing one is taken, unless the new one is
   strictly less important.

RNG: `seed = seed·214013 + 2531011` (u32, starts 0); `r = (seed>>16) & 0x7FFF`;
`rand(a,b) = r · 0.0000305185 · (b-a) + a`. One generator for the whole system.

## Per frame, per instance
- Distance: X and Z only, to the nearest listener.
- Importance = `(1 - min(1, dist / min(2000, NoFutherAttenuationDist))) · priority`.
- Modifier volume and pitch start at 1; each modifier multiplies in: Volume and Pitch modifiers
  by `curve(controller)`, Linear volume by the raw controller (no clamp). A null curve does nothing.
- `gain = clamp(base,0..1) · clamp(modifier,0..1) · distance gain`;
  `pitch = max(0,base) · max(0,modifier)` (not capped).
- Distance gain (OpenAL): `ref / (ref + rolloff · (clamp(d, ref, max) - ref))`, `ref` =
  `AttenuationStartDist`. Revision `eVersion2`: rolloff 1, max FLT_MAX. `eLegacyCompatibility`:
  rolloff 1.5, max = `NoFutherAttenuationDist`. A source that is not alive is heard relative to the
  listener at the origin with ref 1, rolloff 1.
- Position is `(x, y, -z)` for OpenAL (left-handed game space).
- A finished instance is removed.

## Output: where a sound is and how it is panned
The game does no panning itself: per instance it gives OpenAL a position, velocity, reference and
max distance, roll-off and a source-relative flag (`setAll3DParams`), and OpenAL renders the stereo.
- **Listener** (`cSoundSystemPcOAl::update`): listener 0's matrix is the camera's. Position = its
  translation row, `at` = its forward row, `up` = its up row, each with z negated.
- **Source** (`cSoundInstance::acquireOutputBuffer`): if the proxy's source is alive, its matrix and
  velocity come from the owner (`cProxy::getSourceMatrix`, `getSourceVelocity`), not relative. If
  not alive: position 0, velocity 0, ref 1, max FLT_MAX, source-relative, so it sits on the listener.
- **Sound components** (`cSoundComponent`, the source interface at +0x28): always alive. The
  matrix is the component entity's own world matrix (the child's place on the vehicle, from the
  vehicle blueprint's `Children` matrix), **except** while a flag at +0xE8 is set, when it is
  listener 0's matrix: the sound is heard at the camera (distance 0, no direction).
- The flag is set each frame by `cSoundComponent::update` when the component's blueprint `Type`
  (`SoundComponent/cSoundComponentBlueprint/Type`, enum `eSoundComponentType`: `Ambient` 0, `Cab` 1,
  `Passenger` 2, `RailVehicle` 3) is `Cab` or `Passenger`, and the camera is inside the vehicle
  that owns the component (its root entity, +0xF8). `RailVehicle` sounds are always heard from
  their place on the vehicle. Example: the Class 156 has `Cab`, `Engine Cab` and `Engine Cab
  Window` as `Cab`, `Engine Pass` as `Passenger`, and the engine, bogies and horn as `RailVehicle`.
- `cSoundComponent::update` also enables the proxy only while the component's tile is within 3
  tiles of the camera's tile on both axes.
- A `Cab` sound component of a rail vehicle has **no proxy** unless the cab camera is in that
  vehicle, and a `Passenger` one unless the passenger camera is; and only three vehicles of a
  consist, chosen around the camera, have their sound components switched on (sound-train.md).
- **Panning** is the shipped `OpenAL64.dll`'s: OpenAL Soft 1.20.1. No `alsoft.ini` ships, so on
  stereo output without HRTF (HRTF only when Windows reports headphones) it pans with first-order
  horizontal ambisonics (N3D) and this stereo decoder, read from the DLL:
  `L = 0.5·W + 0.288675·Y + 0.0552306·X`, `R = 0.5·W − 0.288675·Y + 0.0552306·X`, where for a source
  in direction (right `r`, forward `f`) `W = 1`, `Y = −√3·r`, `X = √3·f`. A mono source gets:
  ahead 0.596 / 0.596, to one side 1 / 0 (silent in the far ear), behind 0.404 / 0.404, at the
  listener (direction 0) 0.5 / 0.5. Each ear's gain multiplies the instance's gain.
- **Stereo samples** are not placed: OpenAL Soft keeps their channels 30° left and right of
  straight ahead of the listener, so left goes 0.833 / 0.333 and right 0.333 / 0.833.

## Curves
No points: 1. `x <= first.x`: first y. Past the last: last y. Else the first point `i` with
`p[i].x >= x`, linear between `p[i-1]` and `p[i]` (equal x gives the later y).

## Playback of a sample
- One buffer: loops iff the instance is looped.
- Several: looped plays intro, body repeating; a stop lets the body pass finish, then the outro
  (no outro: stops at once). Not looped plays all three once.
- Stopping an instance: looped flag set means graceful stop, else immediate.

## Play state
Bitset in the sound system: INSIDE (bit 0), OUTSIDE (bit 1). `cRailSimSoundSystem::setInCab`
is called by the cab camera (cab view = INSIDE, anything else OUTSIDE). Starts OUTSIDE. A loop or
oneshot with INSIDE/OUTSIDE/BOTH plays only in matching states.

## Where controllers come from
Train sounds (sound components, bogies, joints, the consist-wide sources, which vehicles and
bogies have proxies at all) are in [sound-train.md](sound-train.md). In short, per frame a
sound component sets:
- Every control of the vehicle's control container, under its exact name (so `ENGAUD_*`,
  `AudioRPM`, `InCab`, `InPass`, `MyTrainBrakeControl`... from scripts all arrive).
- `AnimationTime_<animation name>`.
- Floored to 0.01: `BrakeAmount`, `TrainBrakeAmount`, `LocoBrakeAmount`, `WheelSlipAmount`.
- `ControlType`; cargo `CoalAmount`, `DieselAmount`, `WaterAmount` (fraction), `PassengerAmount`.
- `ImpactCount`; `DistanceTravelled` (+= dt · |velocity| while |velocity| > 0.01; the velocity
  is the one the entity sends the component, so `Speed` and `AbsoluteSpeed` are never negative
  for a sound component).
- Bogies set `JointCount`, `Curvature`, `Acceleration`; the consist sources `DistanceToConsist`
  and `JetFighter` (sound-train.md).
- Lua `SetParameter(name, value)` sets a controller directly. Which sound component of the
  vehicle it reaches when a child name is given is not traced (QUESTIONS Q56).
- Named at call sites but not researched: `WindSpeed`, `RainDensity`, `SleetDensity`,
  `HailDensity`, `SnowDensity`, `CouplingState`, `DerailImpactCount`, `SwitchingProgress`,
  `TrafficReleaseInterval`, `ObjectRadius`, `FrontEndLoop`, `ScenarioTrigger`, `NextSoundTime`,
  and the steam ones.

## Differences
See DIFFERENCES.md: the engine mixes in software, uses constant-power panning for mono, the
voice limit is configurable, and loop points count frames.

## Not researched yet (**unverified**)
- Ambient controls (`cAmbientAudioControl`: `AmbientLoop`, `AmbientRandomOneshot` with delay,
  weather, season and hour filters).
- `cRadiusOneshot`, the Lua proxy control, steam exhaust logic, track/weather/junction/traffic/UI
  controls beyond their controller names.
- The `cue ` chunk's "start" label (stored by the loader, use unknown).
- How a vehicle's `ProxyName`/`Type` pick the control file and which object gets which proxy.
- The global modifier chain bank (`cGroupBank`): no shipped control file refers to it.

## IDA references
| What | Address / name |
|---|---|
| Curve evaluate | `kLoud::cCurve::evaluate` 0x1807ac290 |
| Controlled loop update | `kLoud::cControlledLoop::update` 0x1807add30 |
| Triggered oneshot update | `kLoud::cTriggeredOneshot::update` 0x1807ae610 |
| Proxy update, controller ops | `kLoud::cProxy::update` 0x1807b4260; `setController` 0x1807b4620; `addController` 0x1807b4760; `subController` 0x1807b4860; `setControllerBoth` 0x1807b49c0; `getController` 0x1807b4720 |
| Instance constructor, update, distance | `kLoud::cSoundInstance::*` 0x1807a8db0, 0x1807a96c0, 0x1807aa210 |
| Random sample pick | `kLoud::cRandomSampleSound::pickSample` 0x1807af0d0 |
| Instance groups | `kLoud::cInstanceGroup::allowsNewInstance` 0x1807ac950, `registerInstance` 0x1807ac9e0 |
| Voice allocation | `kLoud::cOutputBufferManager::acquire` 0x1807b1280 |
| Instance to OpenAL source: 3D params, volume, pitch | `kLoud::cSoundInstance::acquireOutputBuffer` 0x1807b33a0; `kLoud::cOutputBufferPcOAl::setAll3DParams` 0x1807b1960 |
| Proxy source queries | `kLoud::cProxy::isSourceAlive` 0x1807b3ff0, `getSourceMatrix` 0x1807b4050, `getSourceVelocity` 0x1807b4190 |
| Listener to OpenAL | `kLoud::cSoundSystemPcOAl::update` 0x1807a67c0 |
| Sound component as source | `cSoundComponent::isSourceAlive` 0x180d1d230, `getSourceMatrix` 0x180d1d250 (flag +0xE8), `getSourceVelocity` 0x180d1d2b0 |
| Component per frame: proxy enable, at-camera flag, controllers | `cSoundComponent::update` 0x180d1cae0; `cSoundComponent::setup` 0x180d1c320 (+0xF8 root entity) |
| `eSoundComponentType` table | 0x1816216d0 |
| Stereo decoder | `OpenAL64.dll` (OpenAL Soft 1.20.1), floats at file offset 0x1c9e4c |
| OpenAL source parameters | `kLoud::cOutputBufferPcOAl::setAll3DParams` 0x1807b1960 |
| Instance gain/pitch to OpenAL | `kLoud::cSoundInstancePcOAl::update` 0x1807b2de0 |
| System update, play-state bits | `kLoud::cSoundSystem::update` 0x1807a0000; `isState` 0x1807a0600; `setState` 0x1807a0630; `clearState` 0x1807a0660 |
| In-cab flag | `cRailSimSoundSystem::setInCab` 0x180d14960 |
| Initial controller values | `cSoundComponent::setInitalValues` 0x180d1dbb0 |
| Sample loader | `kLoud::cSampleWav` 0x1807b7af0; `postLoad` in `cSampleWavPcOAl` |
