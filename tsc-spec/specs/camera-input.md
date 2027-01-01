# Camera & input

Status: draft (every player camera read statically)
Related Lua API: ActivateCamera, LookAt, JumpTo, LookAtControl, RestoreCameraToDefault ([scenarios.md](scenarios.md), "Named objects and placed cameras")
Evidence: static analysis in IDA and the game's shipped blueprints / input mapper (2026-12-21). Nothing traced.

## Selecting a camera
Keys from `Kuju/RailSimulatorCore/InputMappers/Drive Mode.xml`:

| Key | Action | Camera |
|---|---|---|
| 1 | `ActivateCabCamera` | cab |
| 2 | `ActivateFollowCamera` | external, on the front of the player's train |
| Shift+2 | `ActivateHeadOutCamera` | head out of the cab window |
| 3 | `ActivateRearCamera` | external, on the rear of the train |
| 4 | `ActivateTrackSideCamera` | trackside |
| 5 | `ActivateCarriageCamera` | passenger view |
| 6 | `ActivateCouplingCamera` | coupling |
| 7 | `ActivateYardCamera` | yard (overhead) |
| 8 | `ActivateFreeCam` | free |
| joystick button 9 | `CycleCamera` | see below |
| Ctrl+= / Ctrl+- | `SwitchToNextFrontCab` / `RearCab` | cab of another vehicle of the train |

Cycle order (0x18091C150): external front → cab → head out left → head out right → free → passenger → coupling → external front. The left side is
first whatever `PrimarySide` says. Without a cab it goes on to head out, without a passenger view to coupling; without a head-out camera it
**stays where it is**, so the ring ends in the cab. From the rear, trackside, yard and derailment cameras it does nothing. A placed (cinematic) camera has no type of
its own (`SetCamera` 0x180918F60), so it goes by the view before that; from one over head out nothing happens. The timer of a timed view ends only
when another camera is taken (0x18091E4B0).
A camera the train has no blueprint for is passed over. A derailment camera also exists; the game selects it itself.
The number keys select; keys that drive the train work in every camera.

## Common to all cameras (`cCameraUpdate`)
| Keyboard | DirectInput code | Flag (+48) |
|---|---|---|
| Up / Down | 200 / 208 | 2 "nearer" / 4 "further" |
| Left / Right | 203 / 205 | 8 / 16 |
| either Shift | 42, 54 | 0x200 fast |
| either Ctrl | 29, 157 | 0x400 modifier |
| right mouse button (hold) | | 0x800 look |

* **Lens zoom** (all but yard and coupling): wheel moves a target `z` by 0.001 per wheel unit (120 a notch), clamped to
  [0, 1]. The shown `z̃` approaches it at a fixed rate `r`. The field of view is `s(z̃)` × the base field of view; the base is
  the engine's global setting: **75 degrees (1.309 rad), the default of `cGraphicsEngine::vf7` 0x180903E80**, which a
  camera copies when it is activated (`cCameraUpdate::vf8` 0x1809E4960 saves the renderer's current value at +0x68) and
  multiplies by `s` each frame (the cab: `s(z̃)` × +0x68, written to renderer +0xDC). The renderer builds the projection
  from that angle as the **horizontal** one (`sub_180791560` 0x180791560: x scale `1/tan(fov/2)`, y scale
  that times the aspect ratio), so at `s = 1` and the default setting the field of view is 75° across, i.e. about 47°
  vertical at 16:9. `s` also scales mouse look.
* **`-SetFOV=<degrees>`** on the command line is the player's only field of view option (no menu entry or saved
  setting was found). It replaces the base with `degrees · π/180 · clamp(1 + (aspect/1.333 − 1)/2, 1, 2)`, where the
  aspect is that of the resolution the game started with. The default 75° is not scaled, so `-SetFOV=75` at 16:9
  gives 87.5°. Only `0 < degrees < 180` counts, otherwise the default stays; the number is read with `strtod`, so
  text after it is ignored. The name is case-sensitive. Options are `NAME` or `NAME=value`, with spaces allowed round
  the `=` and either side allowed in double quotes. The same setter serves the developer script's `setFov` and is
  called by `ActivateCamera` and `LookAt`.
* **Mouse look** speed: `c = 0.004` rad per mouse unit, `0.016` with fast; times `s`. Mouse right turns right, mouse
  down looks down.
* **Head speed** of a joystick: `0.5 + 3.5·clamp(option 53 / 9, 0, 1)` rad/s; option 54 inverts the vertical axis.
* Smoothing, where used: `a = 0.5^(dt / h)`, `shown ← target − (target − shown)·a`, half-life `h`.

## Camera types (`cCameraManager` +0x288, getter `vf22` 0x18091E510)
The manager's current type (`CycleCamera` 0x18091C150, `vf13` 0x1809171E0): 0 cab, 1 external, 2 head out, 5 passenger
(carriage), 6 coupling, 13 free (others 4, 7, 8: trackside, yard and derailment in some order). `SetCabCamera`
(`cCameraManager::vf34` 0x180918BD0) sets type 0 on selecting a cab camera. `OnCameraEnter`'s second argument is
`type == 5` (`cControlContainer::SetLocation` 0x180BAA680), so it is 1 exactly in the passenger view. Only the cab and the passenger
view raise it: [OnCameraEnter](lua-api/OnCameraEnter.md).

### What is drawn from inside
The cab and passenger camera (one class) tells the vehicle it is in, and that engine's tender, that the camera is
inside (location 1) on its first update, and outside (2) when it is left. The vehicle passes it to its children. A
scenery child shows or hides itself by the `ViewType` of its render blueprint: inside hides `ExternalView` (0), outside
hides `InternalView` (1), `AllViews` (2) is always there. So the passenger view shows a car's `InternalView` children
just as the cab view does.
The vehicle's own model follows its `ViewType` in the same way (`cSceneryRender::SetLocation` 0x1808e5770, which
`cAnimObjectRender` shares). Without the field it is `ExternalView` (0x1805f8d20). Some cabs are only a desk, with the walls and
floor in an `AllViews` body.

## Cab (`cCabCameraUpdate`, camType 4) and passenger (camType 5)
The cab view of a rear cab, and going from cab to cab: [consist.md](consist.md), "Changing cab".
Both use `cCabCameraBlueprint`, named by the vehicle's `InteriorInterface` / `CarriageInteriorInterface`
(`InteriorCamera`; the passenger one also has its own `InteriorGeometryID`).

| Field | Meaning |
|---|---|
| `cameraOffset`, `cameraDirection` | eye and first look direction, vehicle axes (X right, Y up, Z forward); zero direction = forward (`sub_1809875F0` 0x1809875F0 turns a direction into yaw and pitch; when its length squared is 0.01 or less, e.g. (0,0,0), both are 0, so the view looks along the vehicle's +Z). The yaw is only worked out when the direction's X is not 0 and the pitch only when its Y is not 0, so (0,0,-1) also looks along +Z (the Class 365's passenger camera, at the coach's rear end, relies on it). The eye's Z also gets the vehicle's `CollisionCentreX` added (`cCabCameraUpdate` 0x180984700 adds the X of `cRailVehicle::GetCollisionCentre` 0x180c04b60, blueprint +376, to the Z offset; the Class 465 pack's Class 365s, with 0.381, rely on it) |
| `HasWindowCamera`, `windowCameraOffset`, `windowCameraDirection` | a second viewpoint at the window |
| `horizontalDirectionalFreedom` | yaw limit either side of the direction, rad; π or more = all round |
| `verticalDirectionalFreedom` | pitch limit, rad, at most 1.47 |
| `MinFOV`, `MaxFOV`, `WindowMinFOV`, `WindowMaxFOV` | `s(z̃) = (1 − z̃)²·(Max − Min) + Min` |
| `Spring?Coefficient`, `Damping?Coefficient` | head sway (below), kN/m and kN·s/m; `?` = X, Y, Z |

* Viewpoints are a ring: seat, window, then any extra viewpoints. Left arrow goes back one, Right goes on one. A new
  viewpoint starts looking along its own direction. The extra ones are the blueprint's `TimelineEntry` list of
  `cCabCameraPosition` (`CameraOffset`, `CameraDirection`, `Vertical/HorizontalDirectionalFreedom`, `MinFOV`, `MaxFOV`,
  `TransitionIn`, `TransitionOut`), each with its own limits. An entry without `CameraDirection` looks straight ahead (the
  Class 156's passenger camera calls it `windowCameraDirection` there, all zero). The Class 317's cab has three and no window; its passenger
  view has one. A vehicle with neither a window nor entries has nowhere to go.
* The change is a glide of 0.6 s with share `0.5 − 0.5·cos(π·t/0.6)` for offset, yaw, pitch, FOV limits and lens (which
  ends all the way out). More arrow presses during it are ignored. Going Right it is a jump instead when neither the new
  viewpoint's `TransitionIn` nor the old one's `TransitionOut` is set; going Left, when neither the old one's `In` nor
  the new one's `Out` is. Seat ↔ window always glides. (The seat's own flags were not looked up; taken as unset.)
* Up / Down zoom the lens in / out (1 per second); `r = 1`/s.
* Mouse look turns the head within the limits.
* Passenger view: the first vehicle of the train with a passenger interior. Ctrl+Left / Right moves to the previous /
  next vehicle that has one.

### Head sway
In both views the eye rides a small rigid body in the vehicle's physics (`cPhysicalCameraProvider`,
`PhysXCar::addCameraManequin`). It is made when the camera is entered or changes vehicle, not on a change of viewpoint.

* Box of side 0.4 m, mass 0.004 t (4 kg), at `cameraOffset` (X and Z negated when the camera is flipped). No gravity, no
  collision, linear damping 0, angular damping 3.75 /s. It starts with the vehicle's velocity and spin.
* Five PhysX distance joints with spring and damper. Each goes from the middle of a face of the box to a point of the
  vehicle 0.7 m from the box's centre in the same direction, so all start 0.5 m long. A joint pulls or pushes only
  outside its range of lengths.

| Face | Range (m) | Spring | Damper |
|---|---|---|---|
| below | 0.5 – 0.5 | 2·SpringY | DampingY |
| left, right | 0.01 – 0.25 | SpringX | DampingX |
| front, back | 0.01 – 0.25 | SpringZ | DampingZ |

* The side joints are therefore always in tension, which adds sideways stiffness across each of them.
* The camera takes the body's whole pose (interpolated between physics steps), so it tilts, including roll, as well as
  moves. The eye is that pose plus `viewpoint − cameraOffset` in its axes; the head's own yaw and pitch are applied
  inside it.
* The body is in the same physics world as the vehicle, so both move on the same clock, and the pose is interpolated for
  drawing. A head moved by the frame time over a vehicle moved in fixed steps is thrown about.
* The vehicle's `AnimatedBodyNodeName` names a node of its own (outside) model, on an animated model by the start of the
  name. Each physics step `M = node to model now · (node to model at rest)⁻¹` is worked out, parents included, and
  the five joints are fixed to the vehicle at `M · point` instead of `point`. No name or no such node: `M` is the
  identity. The head is made at `M · cameraOffset`, turned with `M`; when `M` changes later the joints pull it to the
  new place within about a second. (*static*: node and rest pose `cRailVehicle::RefreshLightsAndAttachMatrix_o8`
  0x180C07747, `M` `cRailVehicle::CalcNodeChainMatrix` 0x180C0AAD0, joints `PhysXCar::updateCameraManequinJoints`
  0x180B7CD50, start `PhysXCar::addCameraManequin` 0x180B7D950.)
  A driver's seat named this way, which the script raises in `OnCameraEnter`, lifts the eye 0.14 m and moves it forward
  0.05 m on entering the cab.
* TrackIR, when present, adds its own rotation and offset on top.
* `cRailVehicle::ApplyLateralSway` (a sideways wobble from 10 m/s) has no callers, so nothing in the game does it.

## External (`cExternalCameraUpdate`)
Shipped blueprint `Cameras/ExternalCamera001`: `MinTargetDistance 3`, `MaxTargetDistance 100`, `FollowTargetMovement` true.
Start and reset: `D = 15 m`, `θ = 0.5 rad`, `φ = 0.3 rad`, zoom speed `v = 7.5 m/s`.

1. Lens: `s = 0.9·(1 − z̃)² + 0.1`, `r = 0.5`/s.
2. Mouse look: `θ += Δx·c·s`, `φ += Δy·c·s`, `φ` in [−1.31, 1.31].
3. Keys, per frame, `k = 4` with fast, else 1:
   * Up: if `D > 3`, `D −= k·v·dt`. Down: if `D < 100`, `D += k·v·dt`. Either way while `v < 25`, `v += 7.5·dt`. Releasing
     Up or Down sets `v = 7.5` (0x180981430; reset 0x18097EA10).
   * Left: `θ += 0.5·k·dt`. Right: `θ −= 0.5·k·dt`.
   * With Ctrl: Left / Right look at the neighbouring vehicle instead, Left **away from** the key 2 end (0x18097FE10), Right towards it (0x180980120; item 7), again and again
     while held, each once the last blend is over (`ApplyMoveInput` 0x18097EB90); Up / Down tilt, `φ ±= 0.5·k·dt` (not clamped).
4. `θ`, `φ` are smoothed with `h = 50 ms`.
5. Look-at point `T` = target vehicle origin + `(0, CollisionCentreY, 0)`. Heading `h` = its forward, flattened. The view
   frame is the heading rotated about Y by `θ`, then about X by `φ` (positive looks down). Camera `C = T − D·forward`.
6. Keeping clear: for the first vehicle of the train the camera is alongside (0 < distance along its box < length): if
   also across the box and 0 to 6 m above the origin, the camera rises to origin + 6 m. Otherwise it stays at least 1 m
   above the terrain (and above scenery, query not read). After a lift, `D = min(max(|C − T|, D), D_max)`, `φ` becomes
   `atan2(C_y − T_y, D)` when that differs by more than 0.001, and the camera is placed again.
7. Target: the consist is a list of vehicles. Key 2 takes its first and key 3 its last, but the other way round when
   the consist has a driver and the driven vehicle is flipped (`cExternalCameraUpdate` 0x180980430 reads the flipped
   byte, `cRailVehicle` +0x15C, of the vehicle at `cConsist` +0x190; its callers are the key handler 0x18097E140, the
   two places that set the camera up and the Ctrl+Left / Right stepping, which is reversed the same way). So key 2 shows
   the end the driven vehicle's front points to, whatever the direction of travel or the reverser. A switch blends `T` and heading over 0.5 s, both taken
   from the two vehicles where they are now; if the new view would face away from the old one (the new vehicle faces the
   other way), `θ` gains π at the end of the blend. A separate `θ`, `φ` is remembered for each end: leaving the front or
   rear vehicle saves them, and coming to one sets them at once, before the blend, which still adds π to them.
   That holds for every change of target, also with Ctrl (`cExternalCameraUpdate::vf11` 0x18097E460). Before the first one the target is the driven vehicle (`vf8`
   0x18097E1E0), so if that is at an end, key 3 or 2 saves the start angles for it. Coming from another camera, keys 2 and 3 go to the vehicle at once (third argument of
   `vf27`, from 0x18091A4D0 and 0x18091A850); only within this camera is there a blend. While one runs, they do nothing.

## Head out (`cHeadOutCameraUpdate`)
Vehicle blueprint `HeadOutCameraBlueprint` → `cHeadOutCameraBlueprint`: `PrimarySide` (`Left` / `Right`),
`CameraLeftOffset`, `CameraRightOffset` (vehicle axes).

* Starts on the primary side, looking forward (`θ = φ = 0`).
* Left arrow: go to the left side; Right: to the right side (yaw returns to 0). Up: look forward. Down: look back
  (`θ = −π` on the left, `+π` on the right; `φ = 0`).
* Yaw limit: left side [−π, 0], right side [0, π] (never into the cab). Pitch ±1.31.
* Lens `s = 0.9·(1 − z̃)² + 0.1`, `r = 0.75`/s. `θ`, `φ` smoothed with `h = 50 ms`.
* Camera = vehicle origin + offset in vehicle axes, turned `θ` about the vehicle's Y then `φ` about X.

## Trackside (`cTrackSideCameraUpdate`)
`Cameras/TrackSideCamera001`: `StepAhead 200`, `NearCameraOffset 7`, `FarCameraOffset 15`,
`UnderCarriageCameraHeight 5`, `OverCarriageCameraHeight 10` (m). Lens only (wheel), no keys, no look.

* A shot: take the point on the track `StepAhead` beyond the leading end of the train (the rear end when moving
  backwards, speed < −0.01 m/s). With `u` uniform in [0, 1):

  | `u` | Position |
  |---|---|
  | < 0.575 | `Far` metres to one side, 1 m above the terrain |
  | 0.575 – 0.85 | `Near` metres to one side, 1 m above the terrain |
  | 0.85 – 0.975 | on the track, `Over` (10 m) above it |
  | ≥ 0.975 | on the track, `Under` (5 m) above it |

  The same `u` picks the side (`u < 0.5`: the other side), so one side only gets the `Far` shot.
* A side shot must see the track, or the third row is used instead: a pick ray from the camera to the track at 0, 0.5,
  1, 1.5 and 2 × `StepAhead` beyond the leading end; it passes at three clear, fails at three blocked. Hits on the
  player's train do not block. The ray ends at the track point itself and is tested twice:
  * against scenery whose render blueprint has `Pickable` `eTrue` (the default; many stations and bridges are `eFalse`),
    on one mesh per object (its collision geometry if it has one, by the look of the code). A hit nearer than the point
    blocks, unless it is the player's train. Procedural vegetation is another manager and is not asked;
  * against the collision of every network (track, road, lofts).
  Before the five looks, a test at the camera's own place can reject the shot (not decoded; a 1 m radius by its look).
  Whether terrain counts is not settled: neither call was seen to test it.
* The camera stays put and looks at the leading vehicle (collision centre).
* When the distance to the train has started to grow (by more than 0.1 m between frames) and is at least `StepAhead`,
  a new shot is taken.

## Coupling (`cCouplingCameraUpdate`)
`Cameras/CouplingCamera001`: `DistanceSide 2`, `NearDistanceTop 5`, `FarDistanceTop 25`.

* Looks at one coupling point (a vehicle end) of the train; starts at the front end, seen from the top, 10 m up.
* Three views: left side, top, right side. Left arrow → left side, Right → right side, Up → top (from a side).
* Top: Up / Down move nearer / further (`v` as the external camera: 7 m/s growing 7.5 m/s² to 25, ×4 fast), within
  [5, 25] m. It looks straight down.
* Sides: `DistanceSide` out from the coupling, level, looking across the train.
* Ctrl+Left jumps to the **front** end of the train's first vehicle, Ctrl+Right to the **rear** end of its last vehicle
  (`cCouplingCameraUpdate::vf24` 0x18098E190: first / last vehicle of the consist; flag +0x7C = 1 front, 0 rear).
  Ctrl+Up / Ctrl+Down (`vf34` 0x18098C800, `vf36` 0x18098CDA0) go to the neighbouring **vehicle** and keep the flag, so
  the same end of it. Up is towards the front **as the player's vehicle faces** (its direction along the track against
  its direction in the consist), Down towards its rear; if that vehicle is turned in the consist, the walk through the
  consist is reversed. At the end of the consist:

  | Player's vehicle | Key past the last vehicle | Result |
  |---|---|---|
  | facing the consist's front | Up (at the first vehicle) | nothing |
  | facing the consist's front | Down (at the last vehicle) | flag 0: rear end of the last vehicle |
  | turned | Up (at the last vehicle) | flag 0: rear end of the last vehicle |
  | turned | Down (at the first vehicle) | flag 1: front end of the first vehicle |

  So facing forwards, the front end of the train is not reached again by Up once the flag is 0: Up stops at the rear end
  of the first vehicle, and only Ctrl+Left gets back.
* **Coupling point** (`PlaceCamera` 0x18098D4F0): vehicle origin + `Z·X_p + Y·max(0, Y_p)`, where `(X_p, Y_p)` is the
  vehicle's `FrontPivotX/Y` (front end) or `BackPivotX/Y` (rear end), read through `cRailVehicle::vf9` 0x180C04C60
  (blueprint +0x168/+0x170). So the height is the blueprint's pivot Y (not a constant), floored at 0, and along the
  vehicle it is the pivot X. (Medium confidence: the field names come from the dictionary order and the +0x178
  `CollisionCentreX` that follows them.)
* **Left** side: the camera sits at `-DistanceSide` along the vehicle's X (X is right, so on its left), and the sides swap
  when the viewed vehicle faces the other way along the consist (the code compares the vehicles' flipped flags), i.e. left
  and right are as seen by someone facing the front of the train.
* Never below terrain + 1 m.

## Yard (`cYardCameraUpdate`)
`Cameras/YardCamera001`: `MinAltitude 100`, `MaxAltitude 500`.

* Directly above the player's vehicle, looking straight down with north (+Z) at the top.
* Starts 300 m up (midway). Up lowers, Down raises at 25 m/s (×8 fast), within the limits. At least 5 m above terrain.

## Free (`cEditCameraUpdate` on `Cameras/EditCamera001`)
`MinSpeed 10`, `MaxSpeed 100` m/s, `MinSpeedAltitude 10`, `MaxSpeedAltitude 100` m.

* Starts where the previous camera was, looking the same way.
* Up / Down fly forward / back along the look direction; Left / Right strafe; Ctrl+Up / Down rise / sink along the
  camera's up axis.
* Speed `V` rises linearly from 10 to 100 m/s as height above terrain goes from 10 to 100 m.
* Two velocity vectors (`ApplyMoveInput` 0x18097B690, `Accelerate` 0x18097BB10), each axis alone: part 1 tops out at
  `V`, part 2 at `7·V`. Both always chase the keys; the camera moves by part 1 plus, while Shift is held, part 2.
  So Shift jumps to `8·V` and letting go drops to `V` at once, with no ramp (the 0x200 flag; the joystick axis 8
  scales part 2 smoothly instead).
* Per axis, per part: a key adds, and no key brakes toward zero (never past it), at `10·max(top, scale·|speed|)`
  per second where `scale` is 1 or 7, then clamped to `±top`. So it takes about 0.1 s to get up to speed.
* Mouse look with `c = 0.004` (fast has no effect), pitch ±π/2, smoothing `h = 30 ms`. Lens as external with `r = 0.5`/s.
* Held at least 1 m and at most 750 m above terrain, and within 2000 m (flat) of the nearer end of the player's train.

## Other (`cUntetheredCameraUpdate`, cinematic, derailment)
Scripted and editor cameras; not used by the number keys.

## IDA references
| Area | Function | Address |
|---|---|---|
| Key table | `cCameraManager::InputActionTable` (static init) | 0x180592000 |
| Field of view | `cGraphicsEngine::SetFOV` 0x180907BA0 (vtable +0x2D0), switch read in `cGraphicsEngine::vf7` 0x180904DF5, put back by `onResetDevice` 0x180908940, `BuildPerspectiveProjection` 0x180791560 | |
| Command line | `ParseCommandLineOptions` | 0x1805DFB70 |
| Cycle | `cCameraManager::CycleCamera` | 0x18091C150 |
| Activation | `ActivateCabCamera` 0x18091A420, `Follow` 0x18091A4D0, `HeadOut` 0x18091AC70, `Rear` 0x18091A850, `TrackSide` 0x18091B0F0, `Carriage` 0x18091B360, `Coupling` 0x18091B7E0, `Yard` 0x18091BA30, `Derailment` 0x18091BC80, `FreeCam` 0x18091BFF0 | |
| Common keys | `cCameraUpdate::OnKeyEvent` (vf24) | 0x1809E5E70 |
| Cab | `Update` 0x180982CB0, `ApplyKeys` 0x1809843C0, `CycleViewPosition` 0x1809832A0 (starts a glide), `PlaceCamera` 0x180984700 (runs it), viewpoint by index 0x180987E50, carriage before / after 0x180986110 / 0x180985C90, `ResetToViewPosition` 0x180986610, `OnAxisInput` 0x1809873B0 | |
| External | `Update` 0x18097D500, `PlaceCamera` 0x18097D6F0, `ApplyMoveInput` 0x18097EB90, `OnAxisInput` 0x1809814C0, `OnTargetChanged` 0x18097E460, `LiftAboveConsistVehicle` 0x180980BB0, `KeepAboveGround` 0x1809808F0 | |
| Head out | `Update` 0x180988010, `PlaceCamera` 0x180988460, `OnKeyEvent` 0x180989350, `OnAxisInput` 0x1809894A0 | |
| Trackside | `Update` 0x180989BF0, `UpdateShot` 0x18098A0E0, `NewShot` 0x18098A460 | |
| Trackside sight | `CanSeeTrack` 0x18098B0A0, `CanSeePoint` 0x18098B3D0, `cSceneryRender::vf17_o48` 0x1808E9200 (`Pickable`, +0x48), `cSceneryRender::pick` 0x1808E9A20 | pick flags 0x101010 |
| Coupling | `Update` 0x18098C160, `OnActivate` 0x18098C3B0, `OnKeyEvent` 0x18098E190, `PlaceCamera` 0x18098D4F0, `vf34` 0x18098C800 (Ctrl+Up), `vf36` 0x18098CDA0 (Ctrl+Down) | |
| Consist order | `cConsistEntityList` vtable 0x1812A2940: a front-to-rear list, `vf13` 0x180C52C70 steps towards the front, `vf14` 0x180C52C40 towards the rear (through `cConsist::vf43` / `vf44`) | |
| Yard | `Update` 0x18098FCB0, `PlaceCamera` 0x18098FF70 | |
| Inside and outside | `cCabCameraUpdate::vf7` 0x180982CB0, `vf8` 0x180982F70, `cEntityContainer::SetLocation` 0x1806F6A00, `cSceneryRender::SetLocation` 0x1808E5770 (`AddToScene` 0x1808EB530, `RemoveFromScene` 0x1808EB6B0) | |
| Head sway | `cCabCameraUpdate::PlaceCamera` 0x180984700 (uses the pose), 0x180986D70 (passes offset and coefficients), `cPhysicalCameraProvider::Update` 0x1809FBCC0, `cPhysicalConsist::CreateInteriorCamera` 0x180B647F0, `vf23` 0x180B64950 (pose), `PhysXCar::addCameraManequin` 0x180B7D950 | |
| Free | `Update` 0x18097AB70, `ApplyMoveInput` 0x18097B690, `Accelerate` 0x18097BB10, `PlaceCamera` 0x18097BE80, `SmoothLook` 0x18097C580 | |

## Open questions
- (Base field of view: answered above; the axis the angle applies to is inferred from the matrix.)
- Scenery queries (external, trackside); extra cab viewpoints' layout in the blueprint.
- Nothing here is checked against the running game.
