# Camera & input

Status: draft (external / chase camera only)
Related Lua API: ActivateCamera, LookAt, JumpTo (specs/lua-api/, not covered here)
Evidence: static analysis in IDA only (2026-12-21). Nothing traced, nothing checked by eye.

## Purpose
The external camera orbits a vehicle of the player's train. The player turns it round the train, tilts it, moves it nearer or
further, and zooms the lens. It follows the vehicle and keeps above other vehicles of the train, the terrain and scenery.
Other cameras (cab, head-out, trackside, passenger, coupling, yard, free) are not specified yet.

## Inputs
| Input | Units | Range | Source |
|---|---|---|---|
| `FollowTargetMovement` | bool | | `cExternalCameraUpdateBlueprint` +8, built-in default true |
| `MinTargetDistance` | m | | +12, built-in default 3 |
| `MaxTargetDistance` | m | | +16, built-in default 100 |
| Target vehicle origin and forward | world | | the vehicle's model matrix (consist.md rule 9) |
| `CollisionCentreY` | m | | target vehicle blueprint (+380) |
| `CollisionWidth`, `CollisionLength` of each vehicle in the train | m | | vehicle blueprint (+384, +392) |
| Move flags (in, out, left, right, fast, modifier) | | | key bindings via the input mapper (which key sets which flag is not read) |
| Mouse axes, wheel, joystick axes 5 and 6 | | | `OnAxisInput` |

The only shipped external camera blueprint (`Kuju/RailSimulator/test/Cameras/TestExternalCam.bin`) has min 0, max 1; it is a
test file. Which blueprint the game really uses is not known, so use the built-in defaults.

## State
Yaw `θ` (+52) and pitch `φ` (+56) are the targets; `θ̃` (+208) and `φ̃` (+204) are what is shown. Distance `D` (+116),
zoom speed `v` (+112), lens zoom `z` (+96) and its smoothed `z̃` (+100), sensitivity `s` (+60), flags (+48).
Start and reset (`ResetView`): `D = 15 m`, `θ = θ̃ = 0.5 rad`, `φ = φ̃ = 0.3 rad`, `v = 7 m/s`.

## Behaviour
1. **Lens zoom.** The mouse wheel moves `z` by 0.001 per wheel unit, clamped to [0, 1]. Each frame `z̃` moves towards `z`
   at 0.5 per second. `s = 0.9·(1 − z̃)² + 0.1`; the field of view is `s` × the base field of view (base not traced).
2. **Mouse look** (while the look button is held, flag 0x800): `θ += Δx·c·s`, `φ += Δy·c·s`, `c = 0.016` with the fast
   flag (0x200), otherwise 0.004, per mouse unit. `φ` is clamped to [−1.31, 1.31] rad.
3. **Keys, per frame** (`ApplyMoveInput`), with `k = 4` when the fast flag is on, otherwise 1:
   - Nearer (flag 2, no modifier): if `D > D_min`, `D −= k·v·dt`. Further (flag 4): if `D < D_max`, `D += k·v·dt`.
     Either way, while `v < 25`, `v += 7.5·dt` (m/s²). Releasing key 200 or 208 (DirectInput Up / Down arrows) sets
     `v = 7 m/s` again.
   - Left (flag 8): `θ += 0.5·k·dt`; right (flag 16): `θ −= 0.5·k·dt` (rad/s).
   - With the modifier (flag 0x400): left / right step the target to the neighbouring vehicle of the train (rule 7) instead of
     turning, and nearer / further tilt instead: `φ += 0.5·k·dt` / `φ −= 0.5·k·dt`. No clamp on this path.
   - Joystick: axes 5 and 6 give values `j_5`, `j_6` = raw / 255 (axis 6 inverted when user option 54 is set).
     `θ −= j_5·r·dt`, `φ −= j_6·r·dt`, `r = 0.5 + 3.5·clamp(option 53 / 9, 0, 1)`; `φ` clamped to ±1.31 rad. Axis 5 is
     cleared after each frame.
4. **Smoothing.** `a = 0.5^(dt / 0.05)`; `θ̃ ← θ − (θ − θ̃)·a`, `φ̃ ← φ − (φ − φ̃)·a` (a 50 ms half-life).
5. **Placing.** Look-at point `T` = target vehicle origin + `(0, CollisionCentreY, 0)`. Heading `h` = the vehicle's forward
   with Y set to 0, normalised. The view frame is the heading frame (up = world Y) rotated about Y by `θ̃`, then about its X
   axis by `φ̃`. With `f` its forward, the camera is at `C = T − D·f`. (So yaw is relative to the vehicle's heading: the camera
   turns with the train; pitch ignores the track gradient.)
6. **Keeping clear**, after placing:
   - Other vehicles (`LiftAboveConsistVehicle`): for each vehicle of the target's train, express `C` in that vehicle's frame
     with the origin moved to its corner: across `x = (C − O)·R + W/2`, up `y = (C − O)·U`, along `l = (C − O)·F + L/2`. The first
     vehicle with `0 < l < L` decides: if also `0 < x < W` and `0 < y < 6`, the camera height becomes that vehicle's origin
     Y + 6 m.
   - Otherwise the ground (`KeepAboveGround`): the camera height is at least the terrain height under it + 1 m; if it is
     above that, a scenery query below the camera can still raise it to the scenery height + 1 m (query not read).
   - After a lift: `D = min(max(|C − T|, D), D_max)` (with `C` at its new height), the new pitch is
     `atan2(C_y − T_y, horizontal length of D·h)`; if it differs from `φ̃` by more than 0.001 rad it becomes the target `φ`,
     `φ̃` is blended once more by rule 4, and the camera is placed again by rule 5.
7. **Target.** At start the camera targets one end of the player's train (`sub_18097F5D0` / `sub_18097F9F0`; which is
   which is not settled). A target switch (rule 3, or the end changing) blends `T` and the view frame to the new vehicle
   over 0.5 s (fraction `min(1, 2·(t − t_switch))`); if the new vehicle faces the other way, `θ` gains π when the blend ends.
   The camera remembers a separate `θ`, `φ` for each end of the train and restores them when retargeted there
   (`OnTargetChanged`).
8. With `FollowTargetMovement` true, the camera's whole frame is written each frame; false is not read.

## Timing
Once per rendered frame, in the camera update, after the vehicles have their poses for the frame. `dt` is the frame time.

## Edge cases
- `D` can pass `D_min` / `D_max` by one frame's step (the test is before the move); rule 6 clamps to `D_max` only after a lift.
- Pitch from the keyboard path (rule 3, modifier) is not clamped.

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| State | `cExternalCameraUpdate::cExternalCameraUpdate`, `ResetView` | 0x18097D370, 0x18097EA10 | Defaults. |
| Inputs | `cExternalCameraUpdate::ApplyBlueprint` | 0x180981140 | Blueprint fields into +172/+176/+180. |
| Inputs | `cExternalCameraUpdateBlueprint::possible_ctor_or_dtor` | 0x180672AC0 | Defaults 1, 3, 100. |
| 1, 3 | `cExternalCameraUpdate::Update` | 0x18097D500 | Lens zoom, timed moves (+188, not specified), calls the two below. |
| 1, 2, 3 | `cExternalCameraUpdate::OnAxisInput` | 0x1809814C0 | Mouse and joystick. |
| 3 | `cExternalCameraUpdate::OnKeyEvent` | 0x180981430 | Zoom speed reset. |
| 3 | `cExternalCameraUpdate::ApplyMoveInput` | 0x18097EB90 | Key moves. |
| 4, 5, 6 | `cExternalCameraUpdate::PlaceCamera` | 0x18097D6F0 | Smoothing, look-at point, re-pitch. |
| 5, 7 | `cExternalCameraUpdate::OrbitPosition` | 0x18097EFA0 | `C = T − D·f`, target blend. |
| 6 | `cExternalCameraUpdate::LiftAboveConsistVehicle` | 0x180980BB0 | Box test, +6 m. |
| 6 | `cExternalCameraUpdate::KeepAboveGround` | 0x1809808F0 | Terrain / scenery + 1 m. |
| 7 | `cExternalCameraUpdate::OnTargetChanged` | 0x18097E460 | Per-end yaw/pitch memory. |
| 7 | `sub_18097F5D0`, `sub_18097F9F0`, `sub_180980120`, `sub_18097FE10` | | Target choice and stepping (direction not settled). |
| 5 | `Matrix::RotationY` | 0x18079F1B0 | |
| 5 | `cRailVehicle::GetCollisionCentre`, `GetCollisionWidth`, `GetCollisionLength` | 0x180C04B60, 0x180C04AB0, 0x180C04B10 | |

## Open questions
- Which keys set which move flags, and which camera key (2 / 3) targets which end.
- Base field of view (+104) and which external camera blueprint the game loads.
- The timed move (+184/+188) and what `FollowTargetMovement = false` does.
- Signs of yaw and pitch (which way is left, which way is up): check by eye.
