# Sound system

Status: draft
Evidence: IDA (`GameManagerVC64.dll`: the `kLoud` library, `cSoundComponent`, `cRailSimSoundSystem`),
622 `.proxyxml` files, 1,555 `.dav` files. Engine: `crates/sound`.

Everything below was read from the code unless a line says **unverified**.
Also run on the game's code (`tools/oracle`) and matching: controllers, loops, oneshots, curves, modifiers,
the random numbers and sample pick, volume and pitch variation, importance, the gain and pitch products,
instance groups, proxy activation, the ambient filter, loop and oneshot timing. The game's `OpenAL64.dll`,
set up by the game's own code and rendering to memory: distance gain, Doppler, panning, stereo samples, the parts
of a sample and their stop, the low-pass filter, the end of a sound and the reverb. Not run: voice allocation, HRTF.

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
  is missing multiplies by 1 (all three kinds: the curve is not evaluated; the linear one also
  logs an error). Confirmed in IDA (QUESTIONS Q36); the old "uninitialised value" reading was wrong.
- A modifier with `ControllerIsGlobal` reads the global controller bank (below) instead of the
  proxy's controllers; a global controller that does not exist also gives factor 1.

### Global controllers
One bank for the whole sound system (the sound system's +0x148 object, `cGlobalControl`), set by the
game, readable by modifiers (`ControllerIsGlobal`) and by ambient controls. Known entries:
`Minutes_Since_Midnight` (integer minutes of the time of day, set by `cSoundManager` 0x180d1fa80 when the
minute changes), `Current_Season` (0 spring ... 3 winter, set by `cTimeOfDay::vf23` 0x18060d2e0; the
value can reach 4, which no ambient filter accepts), `Weather_Type` (environment.md, "Weather sound
controllers"), `WindSpeed`, `RainDensity`, `SleetDensity`, `HailDensity`, `SnowDensity` (same place), and
the volume options (three setters at 0x180d15400, 0x180d15460, 0x180d154c0, each clamping to 0..1).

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
- Whether the instance has finished is never looked at: it holds its place until the loop stops it. So a loop
  whose sound is not looped (30 loops in 11 installed files) plays it once each time the condition starts to
  hold. The same goes for ambient loops, and for a loop that lost its voice.

## Oneshots (`cTriggeredOneshot`)
Trigger 0 IncreasePast `prev < v <= cur`; 1 DecreasePast `cur <= v < prev`; 2 either;
3/4/5 changing up/down/any, gated: skipped while `now <= NextTime`, and a fire sets
NextTime = now + gate (starts 0). 6 EveryIncreasing: needs `cur>prev`, `b = (trunc(prev/V)+1)·V`,
fires if `b>prev` and `cur>=b`. 7 EveryDecreasing: needs `prev>cur`, `b = (trunc(prev/V)-1)·V`,
fires if `prev>b` and `cur<=b` (so from a non-multiple the nearest multiple below is skipped;
reproduced). 8 both, increasing tested first.
`trunc` is `cvttss2si`: a quotient outside i32 gives -2^31, and the ±1 wraps. Only one sound per update.

## Starting a sound
1. A random sound picks `r = rand(0, T)` and takes the first sample whose running sum
   exceeds `r`, else the last. `T` (+0x50) is the sum of the likelihoods: the `Sample` setter (0x1807af070)
   clears it at the first sample and adds each one's.
2. The sample must be loaded.
3. Group: the loop's or oneshot's own group, else the sound's. Room if `count < max`; otherwise
   RejectNew (0) refuses, StopOldest (1) stops the first, StopNewest (2) the last. The values
   are from the enum table `kLoud::eInstanceExceededAction` at 0x181637da0 (Q37).
4. Volume: `VolumeVariation > 0` gives `clamp(base + rand(-var, var), 0, 1)`. Pitch:
   `PitchShiftVariation > 0` gives `max(0, base · 2^rand(-var, var))`.
5. Voice: a free source, else the least important playing one is taken, unless the new one is
   strictly less important.

RNG: `seed = seed·214013 + 2531011` (u32, starts 0); `r = (seed>>16) & 0x7FFF`;
`rand(a,b) = r · 0.0000305185 · (b-a) + a`. One generator for the whole system.

## Per frame, per instance
- Distance: X and Z only, to the nearest listener.
- Importance = `(1 - min(1, dist / min(2000, NoFutherAttenuationDist))) · priority`.
- Modifier volume and pitch start at 1; each modifier multiplies in: a Volume modifier by
  `clamp(curve(controller), 0, 1)`, a Pitch modifier by `curve(controller)` (no clamp), a Linear volume
  modifier by `clamp(controller, 0, 1)` (an out-of-range controller logs an error first; read in
  `cLinearVolumeModifier::applyModifier` 0x1807af820, `cVolumeCurveModifier::vf1` 0x1807afdf0, `cPitchCurveModifier::vf1`
  0x1807afbe0). So each volume modifier is clamped on its own, before the product. A null curve does nothing.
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
  in direction (right `r`, forward `f`, the flat part of the unit direction) `W = 1`, `Y = −√3·r`, `X = √3·f`.
  First, in the front half (less than 90° from ahead) the angle from straight ahead is multiplied by 1.5, up to
  90°; the back half is left alone. A mono source gets: ahead 0.596 / 0.596, from 60° to 90° to one side 1 / 0
  (silent in the far ear), behind 0.404 / 0.404. At the listener (distance 0, or not alive) it counts as straight
  ahead: 0.596 / 0.596. Each ear's gain multiplies the instance's gain. (Run: 600 random placements.)
- **Doppler** (run): `(c − 0.75·vl) / (c − 0.75·vs)`, `c` 343.2, `vl` and `vs` the speeds of listener and source
  along the line from source to listener.
- **Stereo samples** have no place at all (run): no distance gain, no direction and no Doppler, whatever the source
  parameters. Left plays in the left ear only and right in the right, at the instance's gain and pitch. Only
  a modifier on `ListenerDistanceSquared` makes one fade.
- **Low-pass** (cab occlusion; run): the two numbers of the conversion (0x18057f6f0) go to `AL_LOWPASS_GAIN` and
  `AL_LOWPASS_GAINHF` as they are, and the second multiplies on top of the first. The shape is a high shelf of
  slope 1 (Audio EQ Cookbook, its `A` = GAINHF, 5 kHz): GAIN at the bottom, GAIN·GAINHF at 5 kHz, GAIN·GAINHF²
  at the top.

- **End of a sound** (run): when its buffers run out, the last value is held to the end of the 1024-frame block
  counted from where the sound started, then fades to nothing in a straight line over the next 1024 frames.
- **Gain changes** go in a straight line over a block of 1024 frames.

## Effects (option 49 `SoundEAX`)
**Off by default** (`cPlayerProfile::SetDefaults`, profile +0x1C0). It sets the sound system's +82; `-EnableEAX` and
`-DisableEAX` override it. While it is off there is no occlusion filter, no air absorption and no reverb.

- **Air**: every source has `AL_AIR_ABSORPTION_FACTOR` 1: a high shelf (gain at 5 kHz) of 0.99426 for each metre
  past the reference distance, times the roll-off factor. On both the direct sound and the send.
- **Reverb** (`cReverbEffectBlueprint`; sound-train.md says which track sets it): EAX values become EFX ones
  (`EaxReverbToEfx`): levels `10^(mB/2000)`, density `min(1, size³/16)`, the rest as it is. OpenAL refuses a value out
  of its range and the effect keeps its default: `Reverb_Under_Bridges` has a `RoomRollOffFactor` of 100 and gets 0.
- `cRailSimSoundSystem::SetReverb` does nothing for the blueprint already set. With none, the sources stop sending
  but the slot keeps its effect, so what sounds in it dies away.
- **Send**: the source's place in first-order ambisonics, with the occlusion's room filter. On the way it loses what
  the reverb itself would in the same time (`0.001^(metres / (343.3 · decay time))`, and by the high and low decay
  ratios at 5 kHz and 250 Hz), and the room roll-off is added to the source's.
- **What OpenAL Soft 1.20.1 makes of it** (run; ours in `reverb.rs`): four lanes; the tone of the effect; delays with
  early reflections; a late part that feeds itself through damping shelves. Echo and modulation do nothing. New settings
  fade over in one block of 1024 frames, except the filters, which change at once. 300 random cases (mono and stereo,
  occluded, near and far, the reverb changed or taken away while it plays) differ from ours by rounding, about 1e-4 of
  full scale at most, but for two over full scale, where our limiter acts and the loopback has none.

## Curves
No points: 1. `x <= first.x`: first y. Past the last: last y. Else the first point `i` with
`p[i].x >= x`, linear between `p[i-1]` and `p[i]`. So at an x shared by two points (a step) the
earlier y is given, and the later one only above it (run on the game, `tools/oracle`).

## Playback of a sample
- One buffer: loops iff the instance is looped.
- Several: looped plays intro, body repeating; a stop lets the body pass finish, then the outro
  (no outro: stops at once). Not looped plays all three once.
- Stopping an instance: looped flag set means graceful stop, else immediate.
- Resampling is linear, across the joins of the parts and from the body's end to its start (run).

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
- Lua `SetParameter(name, value)` is a call on one entity (`Call("<child>:SetParameter", ...)`): it reaches
  only the sound component of that child entity (its proxy, through the component interface), by a
  plain `set`. It does nothing if that child has no sound component or the component has no proxy at
  that moment (`cSoundComponent::Lua_SetParameter` 0x180d1d5e0). It does not go to the other components
  of the vehicle (Q56).
- `ControlType` is the difficulty option: 0 StopGo, 1 Intermediate, 2 Expert (enum `iEngineSim::eControlType`;
  `IsExpertMode` is "== 2"). It is the player profile's value, not per scenario (Q58).
- Weather proxy and junction, coupling, derailment controllers: see environment.md ("Weather sound
  controllers") and sound-train.md ("Junction, coupling and derailment controllers").
- `NextSoundTime`: a controller of the random ambient proxy control (`cRandomAmbientProxyControl::vf1`
  0x180d28200): when sim time exceeds it, its sound is started and the controller becomes
  `now + interval + a random draw` (the draw's range was not read).
- Named at call sites but not researched: `TrafficReleaseInterval`, `ObjectRadius` (`cRadiusOneshot`),
  `FrontEndLoop`, `ScenarioTrigger` (UI), and the steam ones.

## Sounds by the line
A scenery entity whose blueprint is a `cSoundBlueprint`, or holds one as a child, gives a `cSoundComponent` like a
vehicle's: not a rail vehicle, so it runs while active, hears the ambient volume (group mask 7), and is enabled only
within 3 tiles of the camera's. Its root is the scenery entity, so an animated one (diggers, forklifts) feeds
`AnimationTime_<name>`. On the Great Western route (`00000001…`) there are some 400, all `Type` `Ambient`, their
controls `ambient loop` / `ambient oneshot` ones with `ActivationDistance` 10 to 800 m.

The station controls (`AMB_ST_*`) have `ActivationDistance` 10 m, although their loop ranges over
`ListenerDistanceSquared` up to 2,850,000 (1.7 km). `.proxyxml` and `.proxybin` agree, and `cProxy::update` applies the
distance to ambient controls like any other, so by the code a station is heard only within 10 m (QUESTIONS Q90).
Re-read in IDA: `cProxy::update` 0x1807b4260 makes a proxy with a live source inactive when
`ActivationDistance² <= distance²` (distance² = 3D, listener 0, to the source matrix); the ambient
control uses the same path (it derives `cProxyControl`). Not heard-checked in the game.

## Differences
See DIFFERENCES.md: the engine mixes in software, uses constant-power panning for mono, the
voice limit is configurable, and loop points count frames.

## Ambient controls (`cAmbientAudioControl`)
A proxy control whose `AmbientLoop` list (`cAmbientSoundLooped`) and `AmbientRandomOneshot` list
(`cAmbientSoundRandomOneshot`) each have: `PlayState`, a `Sound`, a `ModifierChain`, `Weathers`
(`Clear`, `Overcast`, `Rain`, `Storm`), `Seasons` (`Spring`, `Summer`, `Autumn`, `Winter`),
`StartHour`/`StartMinute`/`EndHour`/`EndMinute`, `ControllerName` with `ActiveRangeStartValue` and
`ActiveRangeEndValue`; oneshots also `Delay` and `RandomDelayVariation`. Read in IDA (Q33).
- **Filter** (`cAmbientSoundBase::matchesNow` 0x180d25780): true iff `Weathers[Weather_Type]`, `Seasons[Current_Season]`
  and `start <= Minutes_Since_Midnight <= end`, with start = 60·StartHour + StartMinute and end likewise (post-load,
  0x180d25800). Those three values are read from the global controllers (above) each update, as integers. There
  is no wrap past midnight (a start after the end never matches). `Weather_Type` outside 0..3 or
  `Current_Season` outside 0..3 never matches.
- **Loop** (`cAmbientSoundLooped::update` 0x180d258c0), each update of an active proxy: if the play state
  does not allow, or the named controller exists and is outside the active range (an empty or missing
  controller name means no range test), a running instance is stopped. Otherwise: filter true and no
  instance, start one (the instance is a looped sound; the sound's own group applies); filter false and an
  instance, stop it. Deactivating the proxy (`cAmbientAudioControl::onDeactivate`) stops every loop.
- **Random oneshot**: only one oneshot per proxy is "armed" at a time. Each proxy keeps one float per
  oneshot, FLT_MAX at creation (`initProxyData`). When the proxy goes from inactive to active
  (`onActivate`), and again each time an armed oneshot fires, `pickRandomOneshot` (0x180d26700) takes all
  oneshots whose filter is true now, picks one with the global RNG (seeded from the performance counter
  in the original; any uniform pick will do), and arms it for `now + Delay + rand(-RandomDelayVariation,
  +RandomDelayVariation)` (`scheduleNext` 0x180d25d50; `now` = sim time). Per update, an armed oneshot fires when
  `now >= armed time` and its play state allows (`tryFire` 0x180d25ca0): it starts its sound once, the armed
  time becomes FLT_MAX, and the next one is picked and armed. If no oneshot matches at that moment nothing is
  armed until the proxy next becomes active. A oneshot's `ControllerName` and active range are **not** used,
  and the filter is only tested when picking, not when firing.
- `cRandomAmbientProxyControl` (0x180d28200) is a different control: see Not researched.

## Not researched yet (**unverified**)
- `cRadiusOneshot`, the Lua proxy control, steam exhaust logic, track/weather/junction/traffic/UI
  controls beyond their controller names.
- The `cue ` chunk's "start" label: the loader stores its byte offset (cue sample offset · channels ·
  bytes per sample) in the sample at +0x60 and exposes it as seconds (`cSampleWav::getCueStartSeconds`
  0x1807b7930, `getSecondsAfterCueStart` 0x1807b7960); no caller was found in the instance, buffer or
  output code, so it appears unused (Q35).
- Which object gets which proxy beyond sound components, bogies and consist sources (sound-train.md).
  A sound component's file is `Assets\<dir>\<ProxyName>.proxyxml`, loaded by `cProxyControlLoadSync::vf3`
  0x1807b7110 (`<dir>` is "." for sound components); `Type` does not choose the file, only the
  camera and cab behaviour (Q35).
- The global modifier chain bank (`cGroupBank`): no shipped control file refers to it.

## IDA references
| What | Address / name |
|---|---|
| Effects | `cRailSimSoundSystem::SetReverb` 0x180d14dd0, `EaxReverbToEfx` 0x18057f3a0, `EaxOcclusionToLowPass` 0x18057f6f0; `cSoundSourceOAl::ResetSend` 0x1807b2c70, `ResetDirectFilter` 0x1807b2ca0, `SetAirAbsorption` 0x1807b2cc0; `cPlayerProfile::SetDefaults` 0x18089c030 |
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
| Ambient controls | `cAmbientAudioControl::update` 0x180d25e80, `initProxyData` 0x180d260d0, `onActivate` 0x180d262a0, `onDeactivate` 0x180d26330; `cAmbientSoundLooped::update` 0x180d258c0; `cAmbientSoundBase::matchesNow` 0x180d25780; `cAmbientSoundRandomOneshot::tryFire` 0x180d25ca0, `scheduleNext` 0x180d25d50; `cAmbientAudioControl::pickRandomOneshot` 0x180d26700 |
| Modifiers | `kLoud::cModifierChain::applyModifiers` 0x1807ac5f0; `cLinearVolumeModifier::applyModifier` 0x1807af820; `cVolumeCurveModifier::vf1` 0x1807afdf0; `cPitchCurveModifier::vf1` 0x1807afbe0 |
| Play-state test | `kLoud::cPlayStateMask::matchesCurrentState` 0x1807adbb0 |
| Group action enum | `kLoud::eInstanceExceededAction` table at 0x181637da0 |
| Control file load | `cProxyControlLoadSync::vf3` 0x1807b7110 (path `Assets\<dir>\<name>.proxyxml`) |
| Lua `SetParameter` | `cSoundComponent::Lua_SetParameter` 0x180d1d5e0 |
| Sample loader | `kLoud::cSampleWav` 0x1807b7af0; `postLoad` in `cSampleWavPcOAl` |
