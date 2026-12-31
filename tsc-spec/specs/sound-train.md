# Train sound: sound components, audio consists, bogies, joints

Status: draft
Evidence: IDA (`GameManagerVC64.dll`: `cSoundComponent`, `cAudioConsistManager`, `cAudioConsist`,
`cAudioRailVehicle`, `cAudioBogie`, `cAudioCoupling`, `cAudioTrackState`,
`cAudioConsistSoundSource`). Read from the code; nothing here is checked against a trace yet.
The sound system itself (proxies, loops, mixing, output) is in [sound.md](sound.md).

Who makes which proxy:
- A **sound component** (`cSoundComponent`) is the `SoundComponent` of a sound blueprint that a
  vehicle (or other entity) lists as a child. It owns at most one proxy, made from its
  `ProxyName`.
- An **audio consist** (`cAudioConsist`, one per consist) owns: one `cAudioRailVehicle` per
  vehicle (which switches that vehicle's sound components on and off), one `cAudioBogie` per
  bogie with sounds (each with its own proxy), one `cAudioCoupling` per coupling point, two
  consist-wide sources for the track sounds, a derailment source, and the joints.

## Sound component

Flags (byte offsets in `cSoundComponent`): `active` +0x100, `switchedOn` +0x101,
`cameraOk` +0x102, `isRailVehicle` +0x103, `keepOn` +0x104, `ambientVolume` +0x105. The
constructor sets them 0, 0, 0, 0, 0, 1.

### Setup (`cSoundComponent::setup`)
- `root` (+0xF8) = the top of the entity's parent chain (the vehicle).
- Animations of the root's animated render component: their names are cached once, and
  `AnimationTime_<name>` is fed every frame (below).
- If the root is a rail vehicle (it has the interface the code reaches through GUID
  `0EC146F8-…`): `isRailVehicle` = 1, `ambientVolume` = 0, and the vehicle's brake and slip
  values (its interface slot 90) and its impact counter are kept. If the root also has the
  engine interface (GUID `C50935B2-…`: the one `iEngine::vf23` 0x180bcce30 and `cEngine::vf23` answer to,
  so a locomotive or powered unit, not a wagon, tender or coach), `keepOn` = 1 (Q59).
- If the root has the interface of GUID `8BEFCA33-…`, `ambientVolume` = 0.
  (So rail vehicle sounds get group mask 5, other entities' 7; see Start.)

### Whether it runs
The proxy exists iff
`active && (!isRailVehicle || (cameraOk && switchedOn))`.
This is re-evaluated whenever one of the flags changes; when it becomes true the component
**starts**, when false it **stops**.
- `active`: `setActive(on)` (slot 15).
- `switchedOn`: set by `switchOn`, cleared by `switchOff` unless `keepOn`
  (called by the audio rail vehicle, below).
- `cameraOk`: `onCameraChanged` (slot 21), called for every sound component of every audio
  rail vehicle when the camera changes (`cAudioConsistManager::onCameraChanged` →
  `cAudioConsist::onCameraChanged` → `cAudioRailVehicle::onCameraChanged`). It sets
  `cameraOk` = 1, then by the blueprint's `Type`:
  - `Cab`: `cameraOk` stays 1 only if the camera manager reports a cab camera (its slot 15)
    and the vehicle that camera is attached to is `root`; otherwise 0.
  - `Passenger`: the same with the passenger camera (camera manager slot 16).
  - `Ambient`, `RailVehicle`: stays 1.
  A `Cab` sound component therefore has **no proxy at all** unless the camera is in that
  vehicle's cab, and a `Passenger` one unless the camera is in that vehicle's passenger view.

### Start (`cSoundComponent::start`)
1. Make the proxy from `ProxyName` with this component as its source; group mask 7 if
   `ambientVolume`, else 5 (sound.md: bit 1 = `AmbientVolume`, bit 2 = `PauseVolume`);
   enable it.
2. `setInitalValues`: every control of the root's control container goes to the proxy with
   `setControllerBoth(name, value)` (current and previous the same, so nothing triggers).
3. Register for per-frame updates.

### Stop (`cSoundComponent::stop`)
Disable the proxy, destroy it (its instances stop as when a proxy goes inactive), unregister.

### Per frame (`cSoundComponent::update`)
1. If the component's tile is more than 3 tiles from the camera's tile on either axis, the
   proxy is disabled; else enabled.
2. `matrix` := the component entity's world matrix.
3. `atCamera` := `Type` is `Cab` or `Passenger`, and the camera is inside a vehicle, and that
   vehicle is `root` (sound.md, "Output": such a source is heard at the camera).
4. Controllers, all with `setController`:
   - every control of the root's control container, under its name, current value;
   - `AnimationTime_<name>` = that animation's current time, for each cached animation;
   - `BrakeAmount`, `TrainBrakeAmount`, `LocoBrakeAmount`, `WheelSlipAmount` =
     ⌊100·v⌋/100 of the vehicle's four values: the slot 90 object is the rail vehicle's embedded
     `cRailVehicle::cBrakeAudioControllers` (at +0x30, plain storage of four floats; getters slots 0..3
     for those four names in that order, setters slots 4..7). The generic rail-vehicle brake step
     (0x180c08d00) sets `BrakeAmount` and `TrainBrakeAmount` to the train brake assembly's force
     over its maximum (a vehicle without one uses the second assembly) and `LocoBrakeAmount` to 0;
     engines and the wheel-slip setter (`WheelSlipAmount`) were not traced to their sources (Q59);
   - `ControlType` = the player profile's option 0 (`cOptions` slot 7 with 0 →
     `cPlayerProfile` +0x100): 0 StopGo, 1 Intermediate, 2 Expert (`iEngineSim::eControlType`; the
     `IsExpertMode` Lua call is "== 2") (Q58);
   - cargo, per cargo item of the root, by its type: 3 → `CoalAmount`, 4 → `DieselAmount`,
     5 → `WaterAmount` (each amount ÷ capacity), 6 → `PassengerAmount` (the amount);
   - `ImpactCount` = the vehicle's impact count (its slot 99, a plain counter at +0x48 of the
     vehicle); it is incremented by slot 98 (0x180c0e400), which the physics manager's contact
     callback (`cPhysicsManager::vf10` 0x180b5c3d0) calls on the vehicle for each contact report with another
     body (Q59);
   - `DistanceTravelled`: `add(dt · speed)` while `speed > 0.01`, where `dt` is the time
     module's frame time and `speed` is the component's (below).
5. `cProxy::update`.

### Position and speed (`cSoundComponent::onMessage`)
- Message 3 (moved): refresh `matrix` from the entity.
- Message 4 (velocity `v`): store `v`; `speed` := |v| (never negative).
The proxy's source reads `matrix` (or the camera's, when `atCamera`), `v` and `speed`; the
proxy's built-in `Speed` is this `speed` and `AbsoluteSpeed` its absolute value, so both are
non-negative for sound components.

## Audio consist

### Setup (`cAudioConsist::setup`, once)
Walk the consist's vehicles in consist order; `len(v)` is a vehicle's length (rail vehicle
slot 33), `s` the running sum of lengths before it.
- **Rail vehicles** (`createRailVehicles`): one per vehicle at `pos = s + len/2`.
- **Couplings** (`createCouplings`): one at 0, then one at `s + len` after each vehicle.
- **Bogies** (`createBogies`): for each bogie of the vehicle (in reverse order if the vehicle
  is flipped, its slot 12), at `pos = s + len/2 ∓ x`, where `x` is the vehicle blueprint's
  `BogeyPivotX` (forwards of the vehicle's middle; − unflipped, + flipped), with the list of its
  axles: the bogie blueprint's `Axle/HorizontalOffset`, negated in the same way. An axle is at
  `pos + offset`. A bogie with no axles gets none. The bogie's sound control is the vehicle
  blueprint's `BogieAudioControlName`.
- Then each audio rail vehicle runs its setup, which collects the vehicle's sound components
  (every child with the sound component interface).

### Per frame (`cAudioConsist` slot 12), for a consist that is moving or whose follower is set
1. `findClosestForWholeConsist`: with the camera's position `c`, walk the vehicles in order,
   `best` = +∞, `along` = 0. For each vehicle with position `p`: `d² = |p − c|²`; if
   `d² < best`: `best = d²`, `nearest = vehicle`, `along += len(vehicle)`. Keep `best` (+0x4C)
   and `nearest`. (`along` adds the length of every vehicle that was the nearest so far, so it
   is the far end of the nearest vehicle only when the distances fall monotonically to it.)
2. Consist sound sources (+0x160, +0x68): the system's activation distance² `R²` (sound
   system +0x17C):
   - source B (+0x160) enabled iff `R² > best`;
   - source A (+0x68) enabled iff `D² + R² > best`, where `D` is the consist distance (+0x10);
     when enabled, `findClosestTrackPoint` first moves it to the point on the track nearest the
     camera (bisection along the nearest vehicle and its ends, to 0.05 m).
3. Front and rear track states (+0x280, +0x2B8) are set from the front and rear followers
   (`cAudioTrackState::set`): the track's `cTrackSoundBlueprint` and the position along the
   ribbon.
4. **Rail vehicles**: choose up to three (`selectRailVehicles`): walk in consist order with
   `best` = +∞; for each, `e = |along − pos|`; if `e < best`: `second = first`, `first = this`,
   `best = e`; else if `third` is empty: `third = this`. Every other vehicle that was chosen
   last frame is switched off (`cAudioRailVehicle::switchOff`); the three chosen are switched
   on (`switchOn`). The same choice is made for **bogies** (their `update` / `switchOff`).
   Only these vehicles' sound components and these bogies' proxies exist.
5. `updateJoints` (below).
6. **Couplings**: the coupling with the smallest `|along − pos|` is the live one; if it
   changed, the old one is switched off; the live one is updated.
7. Derailment, pending coupling / uncoupling (not researched).
8. Speed and acceleration: `speed` (+0x35C) := speed of the vehicle nearest the camera (object `+40`,
   its `GetSpeed`; not the consist's, see consist.md "Speeds"); with `dt`
   (+0x3A4) the frame time, `Acceleration` (+0x370) := (speed − previous speed) / dt if
   `dt > 0`, else 0.
9. Sources A gets `DistanceToConsist` := `D`, and `JetFighter` := −1 if the consist is the
   player's (slot 77) and the camera type is neither 4 nor 13, else `D`. Both sources then
   enable only the proxy for the current track type and update it.

### Rail vehicle switch on / off
- `switchOn`: for each of its sound components, `switchOn` then `setActive(1)`.
- `switchOff`: for each, `switchOff`; if the rail vehicle is **silent** (+0x40), also `setActive(0)`. `switchOn` on a
  silent one does the same as `switchOff`.
- Setup makes an engine (`cEngine`) silent if it is out of use (`DisabledEngine`) or its consist has no driver
  (`cConsist::GetDriver`). Coaches and wagons never are. So engines with a driver, the player or the computer, stay switched on
  once they have been among the three, and coaches and wagons do not.

### Which consists are heard
Every consist has its audio consist, the player's or not. `cAudioConsist::vf12` does nothing for one that
- stands still (speed exactly 0) and has no driver, or
- has both its front and its rear follower more than 2 tiles from the camera's tile, on either axis.

### Bogies (`cAudioBogie::update`)
- `Curvature`: target `k` = |curvature of the track at the bogie| (1/m, the follower's ribbon,
  slot 20); `k` = 0 if `k < 0.001`, or if the consist's signed speed (`cAudioBogie` slot 4) is in
  (−0.2, 0.2) m/s. The kept value moves
  towards `k` by at most `0.002 · dt` per frame (`dt` = consist +0x3A4, 0.0333 when there is no
  consist).
- The proxy is made from the bogie's sound blueprint on first update (group mask unchanged),
  enabled, and fed `JointCount` (+0x18), `Curvature`, `Acceleration` (the consist's), then
  updated. `switchOff` destroys the proxy and sets `JointCount` to 0.
- Source matrix: the bogie's world matrix; position is made tile-relative (1024 m tiles).

### Reverb (`cAudioConsistSoundSource::UpdateReverb`)
- Run by source B whenever its track is set (`SetTrack`), only for the consist whose driver is the player. `R` is 300 m.
- The place is the point `findClosestTrackPoint` found: that of the train nearest to the camera, not past its ends.
- If the `ReverbEffect` of the track sound blueprint there is not the one set last, it is loaded and set (sound.md,
  "Effects"); an empty one sets none. Where the track has no sound blueprint, the last one stays.
- A derailment (`cAudioConsist::OnDerailed`) stops the sources and sets no reverb. The last one is forgotten when the
  sound manager is reset (`ForgetReverb`).

## Joints (`cAudioConsist::updateJoints`)
Joints are points running along the train, in metres from the front, kept in a list.
- `v` = consist speed (negated if the front vehicle is flipped), `step = v · dt`.
- **Forwards** (`v > 0`), with `J` the front track's `DistancebetweenJoints` (`> 0`): if the
  front track's sound blueprint changed this frame, a joint is added at 0 and `frontRun` = 0;
  else `frontRun += step`, and when `frontRun > J` a joint is added at 0 and `frontRun −= J`.
  The rear run is kept the same way (with the front's `J`) without adding joints. Junction
  clatter: if the front track says "clatter", `next` counts down by `step`; when it is below 0 a
  joint is added at 0 and `next` := `U·(X − X/4) + X/4`, where `X` is the front track's
  `JunctionClatterDistance` and `U` a draw from the game's global RNG
  (`seed = seed·214013 + 2531011`, `U = ((seed >> 16) & 0x7FFF) · 0.000030518509`).
- **Backwards** (`v ≤ 0`): the same at the rear, joints added at the consist length, with the
  rear track.
- Every joint moves by `step`. For each of the three chosen bogies with a proxy, for each axle
  at `bogie pos + axle offset`, a joint that crossed it this frame (strictly, either way)
  adds 1 to that bogie's `JointCount`.
- Joints past the end they move towards (below 0 going backwards, beyond the consist length
  going forwards) are dropped.

## Track state (`cAudioTrackState`, front and rear)
- The sound blueprint (`cTrackSoundBlueprint`) is that of the ribbon's
  `cTrackNetworkTrackBedRumble` property at the position; without one, the
  `DefaultBedRumbleSound` of the track section blueprint there.
- "Changed" (+0x30): the blueprint differs from the previous frame's.
- "Clatter" (+0x31): within `JunctionClatterDistance` of either end of the ribbon, where the node
  at that end joins more than two ribbons.

## IDA references
| What | Where |
|---|---|
| Sound component | `cSoundComponent::setup` 0x180d1c320, `update` 0x180d1cae0, `setActive` 0x180d1ca70, `onCameraChanged` 0x180d1d3c0, `switchOn` 0x180d1d1a0, `switchOff` 0x180d1d1e0, `start` 0x180d1d9d0, `stop` 0x180d1db10, `setInitalValues`, `onMessage` 0x180d1c9d0 |
| Blueprint `Type` enum | `eSoundComponentType` table 0x1816216d0 |
| `ControlType` | `cOptions::vf7` 0x1805e53e0 case 0 → `cPlayerProfile::vf54` 0x1808a08b0 (+0x100) |
| Camera change | `cAudioConsistManager::onCameraChanged` 0x180d20370, `cAudioConsist::onCameraChanged` 0x180d2dc80, `cAudioRailVehicle::onCameraChanged` 0x180d35740 |
| Consist setup | `cAudioConsist::setup` 0x180d2c5e0, `createBogies` 0x180d2e9e0, `createCouplings` 0x180d2f050, `createRailVehicles` 0x180d2f260 |
| Consist per frame | `cAudioConsist::vf12` 0x180d2ce40, `findClosestForWholeConsist` 0x180d2dd30, `findClosestTrackPoint` 0x180d2e180, `selectRailVehicles` 0x180d31a40, `updateJoints` 0x180d30af0 |
| Rail vehicle | `cAudioRailVehicle::cAudioRailVehicle` 0x180d351b0, `setup` 0x180d35270, `switchOn` 0x180d35680, `switchOff` 0x180d355c0 |
| Bogie | `cAudioBogie::cAudioBogie` 0x180d2b450, `update` 0x180d2b590, `switchOff` 0x180d2b850 |
| Reverb | `cAudioConsistSoundSource::SetTrack` 0x180d32f90, `UpdateReverb` 0x180d337c0, `ForgetReverb` 0x180d20280; `cAudioConsist::OnDerailed` 0x180d2d880; `R²` = 90000 from `cRailSimSoundSystem::ctor` 0x180d13c6c |
| Bogie speed | `cAudioBogie::getConsistSpeed` 0x180d2bae0 |
| Track state | `cAudioTrackState::set` 0x180d36bc0, `update` 0x180d35fe0, `getJunctionClatterDistance` 0x180d36cf0 |
| Consist sources | `cAudioConsistSoundSource::enable` 0x180d343a0, `disable` 0x180d343f0, `setController` 0x180d34320, `updateProxies` 0x180d34290, `addTrackProxy` 0x180d33f30 |
| Junction, coupling | `cJunctionAudioManager::addJunction` 0x180d21cc0, `setSwitchingProgress` 0x180d21e90, `removeJunction` 0x180d21f00; `cAudioConsist::doPendingCoupling` 0x180d32460, `doPendingUncoupling` 0x180d32250, `onDerailImpact` 0x180d329d0 |
| Brake controllers | `cRailVehicle::cBrakeAudioControllers` (vtable stored at vehicle +0x30), generic brake step 0x180c08d00 |
| Controller names | `JointCount` 0x1823caf60, `Curvature` 0x1823cafd8, `Acceleration` 0x1823cb078, `DistanceToConsist` 0x1823caee8, `JetFighter` 0x1823caef0, `DerailImpactCount` 0x1823caff0, `CouplingState` 0x1823cb090 |

## Junction, coupling and derailment controllers
- **Junction** (`cJunctionAudioManager`, one proxy per switching junction, from the junction blueprint's
  `JunctionAudioControlName`): `addJunction` 0x180d21cc0 creates it, `setSwitchingProgress` 0x180d21e90 sets
  `SwitchingProgress` and updates it, `removeJunction` 0x180d21f00 destroys it. The driver is the junction
  pattern's per-frame update (`Network::cTurnoutPattern::vf27`, and the single slip, double slip and 3-way
  equivalents): progress = (switch time · progress + dt) / switch time, 0 to 1 over the state's
  switch time; on reaching 1 the proxy is removed (Q34).
- **Coupling** (`cAudioConsist::doPendingCoupling` 0x180d32460, `doPendingUncoupling` 0x180d32250): the
  `CouplingState` controller of the chosen coupling's proxy is set to +1 when coupled and -1 when uncoupled
  (once; it stays there). The pending flags (+0x3A8 couple, +0x3A9 uncouple) and index (+0x3AC) are set by
  `cConsistManager::Couple` and `AttemptUncoupling` (consist.md). The proxies come from each vehicle blueprint's
  `CouplingAudioControlName`: number 0 at the front of the train from the first vehicle, then one behind each vehicle.
- **Derailment** (`cAudioConsist::vf12`): the consist-wide derailment proxy gets `DerailImpactCount` =
  a counter (+0x390) incremented by `cAudioConsist::onDerailImpact` 0x180d329d0 (slot 6) and once more
  at one other point of `vf5` when a flag (+0xB) is clear.
- `ControlType`: above.

## Not researched yet
- Which proxies the consist sources hold (`addTrackProxy`: the track blueprints'
  `RumbleAudioControlName`, `TingleAudioControlName`, …) and how `D` (+0x10) is computed.
- Exact meaning of the camera manager slots (cab camera slot 15, passenger slot 16, inside
  flag +0x188, type slot 22) and the camera types 4, 5 and 13.
