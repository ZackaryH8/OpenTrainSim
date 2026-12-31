# Animation, nodes and cab display

Status: draft (IDA-confirmed; end-to-end checked on the Class 375 doors in the viewer).
File format: `formats/ban.md`.

## Where clips come from
- Vehicle `RenderComponent/cAnimObjectRenderBlueprint/AnimSet/cAnimation {AnimationID, AnimationName}`:
  named clips scripts and controls use. `AnimationName` is a path without `.ban`.
- Scenery `cAnimSceneryRenderBlueprint::cAutoAnimation`: the first one loops forever. Start time is random
  0..60 s (MSVC LCG `214013·s+2531011`, `((s>>16)&0x7fff)/32768 · 60`). Probability is always 0.
  A vehicle's children do this too, such as the drivers of the Class 166 and 465 (`cAnimSceneryBlueprint`).
- Cab elements with a non-empty `AnimationName`: lever, notched lever, irregular notched lever, push button,
  `GeometryOutput`, `GeometrySlaveOutput`.

## Junction levers
`cAnimObjectRender` never plays by itself. A lever's blueprint (`cAnimProceduralSceneryBlueprint`) is moved by its
junction pattern (`vf34`): it sets the animation named by the track rules' `sPatternEntityDesc.AnimID` (`Switch`) to a
ratio of its length; of two `AnimSet` entries with one id the last wins. With `b` the blade value (0..1, 1 at rest):
turnout and single slip `b` when the state is not 0, else `1−b`; double slip `b` when the state is above 1, else `1−b`;
three-way rests at 0.5 (straight), 0 (left), 1 (right), each half taking the whole transition time.

## Lua (cAnimObjectRender)
- `AddTime(name, dt)`, `AddAnimTime` (alias), `SetTime(name, t)`: clamp time to [0, length]; return the overshoot
  (positive past the end, negative before the start, 0 inside). Not the time remaining.
- `Reset(name)` sets time 0. `SetAnimTime` clamps; returns nothing.
- Scenario animations (`cScenarioAnimRender`): `PlayAnim(name, loop, speed)`, each frame `t += dt·speed`; looping wraps,
  otherwise stops at the end (speed>0) or 0 (speed<0). `StopAnim`, `GetAnimTime`, `GetAnimLength`.
- Engine-internal setters wrap instead of clamping (past length subtract length, below 0 add it).

## Exterior animation (`cExteriorAnimation`: ControlName, AnimationID, AnimStyle, DifficultyType)
Styles: Once 0, Toggle 1, Continuous 2, BackAndForthOnce 3, BackAndForthContinuous 4.
- Start (control value changes): value 1 and not running: play forwards from 0. Toggle only: value 0 plays reversed from the end.
- Per frame: if `progress + dt <= length` advance. Otherwise Once: set end, stop. Toggle: end if value ≠ 0 else 0, stop.
  Continuous: value 0 → end and stop, else wrap. BackAndForthOnce: reversed → 0 and stop, else bounce (`2L − reach`).
  BackAndForthContinuous: reversed and value 0 → stop at 0, else bounce.
- Gated by `DifficultyType` at the player's level (`IsExteriorAnimEnabled`).

## Cab animation
Ratio `r = (v − min)/(max − min)` (1 if max ≤ min), clip time = length · clamp(r, 0, 1).
Cab and exterior models are separate targets and may share node names with different places (Class 156
`wiper01_a`..`wiper02_c`): cab element clips move only the cab; script and exterior clips only the vehicle's model.

`cInteriorVisibilityObject`: node visible while `lower ≤ x ≤ upper`, x = value ("Value") or target ("Target").
`cInteriorMultiRefLever`: output control = lerp(OutputAtMin, OutputAtMax, clamp ratio over MinimumValue..MaximumValue).

Showing or hiding a node affects its own mesh only, not its children's: the game keeps one flag per node
(`sub_1809F1050`, 1809F1050). Inferred (how the draw reads the flag is not traced) from the AP Class 365 cab, whose
unlit DRA cap `DRAbutton` is a child of the lit `DRAon`, which is hidden while the DRA is off.

## Wheels
Bogie blueprint (`cBogeyBlueprint`) `Axle {Radius, NodeId}`. Each update the axle node is turned about its own
X axis by `distance / Radius × factor` (`cAxle::RotateWheel` builds the rotation with `Matrix::RotationX`, applied to
the node's current matrix, so the angle accumulates). The bogie's own `Geometry` node is yawed by
`cBogey::ApplyYawToNode` (not implemented; the angle comes from the bogie pose, consist.md rule 9). Bogie
`Animation`/`AnimationId` are only set on steam bogies.

`distance` is signed in the vehicle's own facing, so a flipped vehicle's wheels turn the opposite way to those of
the others in its train: the same sign as its movement (consist.md rule 11). Two paths supply it:

- **Physics** (`cConsist::SyncGeometriesToPhysicsConsist`): `m` is the bogie's new world position minus its old
  one, with the vertical part dropped. For each axle, `distance = m · f̂`, where `f̂` is the unit facing of the
  axle's track follower (the track tangent, reversed if the follower faces against the ribbon). Nothing turns
  when `|m| ≤ 0.001 m` in that update. `factor` is a per-axle float from the physics consist. It looks like a
  wheel slip ratio (guess; its writer is not traced).
- **Timetable movement** (`Network::cPathFollower::moveConsist`): the train's distance is negated if the lead
  vehicle is flipped, then negated again for each vehicle that is flipped. `factor = 1`.

That the axle followers face the same way as their vehicle is inferred from `moveConsist` giving them the
vehicle's signed distance; where their facing is set up is not traced.

## IDA references
| Name | Address |
|---|---|
| `cChildControl::ProcessExteriorAnimation` | 0x180bb3150 |
| `cChildControl::FinishExteriorAnimation` | 0x180bb3620 |
| `cChildControl::SetAnimationRatio` | 0x180bb36b0 |
| `cChildControl::vf4` (value changed) | 0x180bb20e0 |
| `cVisibilityObjectHandler::Update` | 0x180bb3780 |
| `IsExteriorAnimEnabled` | 0x180bb2c30 |
| `cAnimSceneryRender` | 0x1808f16f0 |
| `cAxle::RotateWheel` | 0x180c57100 |
| `cAxle::vf19` (distance from `m`, then `RotateWheel`) | 0x180c56f50 |
| `cBogey::vf42` (every axle, given distance) | 0x180c50900 |
| `cBogey::vf40` (physics pose, works out `m`) | 0x180c4fcc0 |
| `cBogey::RollAxlesByMovement` | 0x180c50580 |
| `cRailVehicle::RotateBogieWheels` (timetable path) | 0x180c0a9f0 |
| `cRailVehicle::SetBogeyPoseFromPhysics` | 0x180c0a890 |
| `cConsist::SyncGeometriesToPhysicsConsist`: factor array at +0xC8 of the physics state | 0x180c305c0 |
| `Network::cPathFollower::moveConsist` | 0x18086a3d0 |
| `cRailVehicle::GetFlipped` (byte +0x15C) | 0x180c04e40 |
| `cNetworkFollower::vf12` (follower facing) | 0x180b270f0 |
| `cBogey::ApplyYawToNode` | 0x180c50400 |
| `Matrix::RotationX` | 0x18079f120 |
| `LoadAnimationFile` | 0x181138630 |
| Rotation keys: decode, sample, blend | `cAnimation2::DecodeRotationKey` 0x1811418b0, `SampleRotation` 0x181141360, `cAnimation2::vf0` 0x181141d10 (pose), `vf1` 0x181141ef0 (blend) |
| Quaternion to node matrix | `cShapeAnimationController::buildParentRelativeMatrices` 0x181139ce0 |

## Rotation key convention (`.ban`, Q38)
A key is three words: x and y as 15-bit values `(v & 0x7FFF - 16384)/16384`, z as `(v - 32768)/32768`, and w
rebuilt as `sqrt(1 - x² - y² - z²)` times a sign table indexed by bit 15 of the first word; bit 15 of the second
word says the key is stored negated (it is negated back when sampled, and the blend of two keys uses the
negation to take the short way). Samples are blended linearly and renormalised. The node matrix is then
built from `(x, y, z, w)` with the usual column-vector formula `R(q)` (row 0 = `1-2(y²+z²), 2(xy-zw), 2(xz+yw)`,
row 1 = `2(xy+zw), 1-2(x²+z²), 2(yz-xw)`, row 2 = `2(xz-yw), 2(yz+xw), 1-2(x²+y²)`), written row by row into the
row-vector matrices the game uses (`v' = v·M`, translation in the fourth row). A column-vector matrix read as a
row-vector one is its transpose, so the turn that is applied is the **inverse** of `q`. That is why the
engine's conjugate `(-x, -y, -z, w)` is right (Q38); no other flip is involved.

## Open questions
- Whether the wheel rotation is applied before or after the node's rest rotation (engine: after).
- What writes the per-axle wheel `factor`, and where an axle follower's facing is set.
- Coupling animations (`cCouplingTypeBlueprint.Anim`) not wired.

## Wiper mask texture (from the shipped `WiperMotion.exe`)
The tool that makes wipers writes a texture (`.ace`, square grid) that says, per pixel, when in the wipe
each of two wipers last covers it. It steps through the wiper animation in 2048 steps j = 0…2047 and
fills each wiper's shape with t = 65535 − round(65534 · j / 2048), later steps drawing over earlier
ones. A pixel no wiper reaches stays 65535. Wiper 1's t is stored in red (low byte) and green (high
byte); wiper 2's in blue (low) and alpha (high). Which shader reads it, and how it compares t with the
animation position (`GetWiperValue`), is not yet looked up; `TrainGlassWeatherEffects.fx` is the
likely one (see the TS12 guide in `dev/Docs`, "wiper mask").

