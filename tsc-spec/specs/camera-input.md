# Camera & input

Status: draft (every player camera read statically)
Related Lua API: ActivateCamera, LookAt, JumpTo, RestoreCameraToDefault (specs/lua-api/, not covered here)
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

Cycle order: external → cab → head out (first side) → head out (other side) → free → passenger → coupling → external.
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
  the engine's global setting (value not read). `s` also scales mouse look.
* **Mouse look** speed: `c = 0.004` rad per mouse unit, `0.016` with fast; times `s`. Mouse right turns right, mouse
  down looks down.
* **Head speed** of a joystick: `0.5 + 3.5·clamp(option 53 / 9, 0, 1)` rad/s; option 54 inverts the vertical axis.
* Smoothing, where used: `a = 0.5^(dt / h)`, `shown ← target − (target − shown)·a`, half-life `h`.

## Cab (`cCabCameraUpdate`, camType 4) and passenger (camType 5)
Both use `cCabCameraBlueprint`, named by the vehicle's `InteriorInterface` / `CarriageInteriorInterface`
(`InteriorCamera`; the passenger one also has its own `InteriorGeometryID`).

| Field | Meaning |
|---|---|
| `cameraOffset`, `cameraDirection` | eye and first look direction, vehicle axes (X right, Y up, Z forward); zero direction = forward |
| `HasWindowCamera`, `windowCameraOffset`, `windowCameraDirection` | a second viewpoint at the window |
| `horizontalDirectionalFreedom` | yaw limit either side of the direction, rad; π or more = all round |
| `verticalDirectionalFreedom` | pitch limit, rad, at most 1.47 |
| `MinFOV`, `MaxFOV`, `WindowMinFOV`, `WindowMaxFOV` | `s(z̃) = (1 − z̃)²·(Max − Min) + Min` |
| `Spring?Coefficient`, `Damping?Coefficient` | head sway (not read) |

* Viewpoints are a ring: seat, window, then any extra viewpoints. Left arrow goes back one, Right goes on one. A new
  viewpoint starts looking along its own direction.
* Up / Down zoom the lens in / out (1 per second); `r = 1`/s.
* Mouse look turns the head within the limits.
* Passenger view: the first vehicle of the train with a passenger interior. Ctrl+Left / Right moves to the previous /
  next vehicle that has one.

## External (`cExternalCameraUpdate`)
Shipped blueprint `Cameras/ExternalCamera001`: `MinTargetDistance 3`, `MaxTargetDistance 100`, `FollowTargetMovement` true.
Start and reset: `D = 15 m`, `θ = 0.5 rad`, `φ = 0.3 rad`, zoom speed `v = 7 m/s`.

1. Lens: `s = 0.9·(1 − z̃)² + 0.1`, `r = 0.5`/s.
2. Mouse look: `θ += Δx·c·s`, `φ += Δy·c·s`, `φ` in [−1.31, 1.31].
3. Keys, per frame, `k = 4` with fast, else 1:
   * Up: if `D > 3`, `D −= k·v·dt`. Down: if `D < 100`, `D += k·v·dt`. Either way while `v < 25`, `v += 7.5·dt`. Releasing
     Up or Down sets `v = 7`.
   * Left: `θ += 0.5·k·dt`. Right: `θ −= 0.5·k·dt`.
   * With Ctrl: Left / Right look at the neighbouring vehicle instead; Up / Down tilt, `φ ±= 0.5·k·dt` (not clamped).
4. `θ`, `φ` are smoothed with `h = 50 ms`.
5. Look-at point `T` = target vehicle origin + `(0, CollisionCentreY, 0)`. Heading `h` = its forward, flattened. The view
   frame is the heading rotated about Y by `θ`, then about X by `φ` (positive looks down). Camera `C = T − D·forward`.
6. Keeping clear: for the first vehicle of the train the camera is alongside (0 < distance along its box < length): if
   also across the box and 0 to 6 m above the origin, the camera rises to origin + 6 m. Otherwise it stays at least 1 m
   above the terrain (and above scenery, query not read). After a lift, `D = min(max(|C − T|, D), D_max)`, `φ` becomes
   `atan2(C_y − T_y, D)` when that differs by more than 0.001, and the camera is placed again.
7. Target: key 2 takes the front vehicle, key 3 the rear one. A switch blends `T` and heading over 0.5 s; if the new
   vehicle faces the other way, `θ` gains π at the end of the blend. A separate `θ`, `φ` is remembered for each end.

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
  player's train do not block.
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
* Ctrl+Left / Right (and Ctrl+Up / Down) step to the neighbouring coupling towards the front / rear.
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
* Speed `V` rises linearly from 10 to 100 m/s as height above terrain goes from 10 to 100 m; fast makes it `8·V`.
  Acceleration and braking are `10·V`/s (`200·V`/s with fast), so it is nearly immediate.
* Mouse look with `c = 0.004` (fast has no effect), pitch ±π/2, smoothing `h = 30 ms`. Lens as external with `r = 0.5`/s.
* Held at least 1 m and at most 750 m above terrain, and within 2000 m (flat) of the nearer end of the player's train.

## Other (`cUntetheredCameraUpdate`, cinematic, derailment)
Scripted and editor cameras; not used by the number keys.

## IDA references
| Area | Function | Address |
|---|---|---|
| Key table | `cCameraManager::InputActionTable` (static init) | 0x180592000 |
| Cycle | `cCameraManager::CycleCamera` | 0x18091C150 |
| Activation | `ActivateCabCamera` 0x18091A420, `Follow` 0x18091A4D0, `HeadOut` 0x18091AC70, `Rear` 0x18091A850, `TrackSide` 0x18091B0F0, `Carriage` 0x18091B360, `Coupling` 0x18091B7E0, `Yard` 0x18091BA30, `Derailment` 0x18091BC80, `FreeCam` 0x18091BFF0 | |
| Common keys | `cCameraUpdate::OnKeyEvent` (vf24) | 0x1809E5E70 |
| Cab | `Update` 0x180982CB0, `ApplyKeys` 0x1809843C0, `CycleViewPosition` 0x1809832A0, `ResetToViewPosition` 0x180986610, `OnAxisInput` 0x1809873B0 | |
| External | `Update` 0x18097D500, `PlaceCamera` 0x18097D6F0, `ApplyMoveInput` 0x18097EB90, `OnAxisInput` 0x1809814C0, `OnTargetChanged` 0x18097E460, `LiftAboveConsistVehicle` 0x180980BB0, `KeepAboveGround` 0x1809808F0 | |
| Head out | `Update` 0x180988010, `PlaceCamera` 0x180988460, `OnKeyEvent` 0x180989350, `OnAxisInput` 0x1809894A0 | |
| Trackside | `Update` 0x180989BF0, `UpdateShot` 0x18098A0E0, `NewShot` 0x18098A460 | |
| Coupling | `Update` 0x18098C160, `OnActivate` 0x18098C3B0, `OnKeyEvent` 0x18098E190, `PlaceCamera` 0x18098D4F0 | |
| Yard | `Update` 0x18098FCB0, `PlaceCamera` 0x18098FF70 | |
| Free | `Update` 0x18097AB70, `ApplyMoveInput` 0x18097B690, `Accelerate` 0x18097BB10, `PlaceCamera` 0x18097BE80, `SmoothLook` 0x18097C580 | |

## Open questions
- Base field of view.
- Head sway springs; scenery queries (external, trackside); extra cab viewpoints' layout in the blueprint.
- Which side of a coupling is "left" when the vehicle is turned; the order couplings are stepped in.
- Nothing here is checked against the running game.
