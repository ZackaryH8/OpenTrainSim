# Animation, nodes and cab display

Status: draft (IDA-confirmed; end-to-end checked on the Class 375 doors in the viewer).
File format: `formats/ban.md`.

## Where clips come from
- Vehicle `RenderComponent/cAnimObjectRenderBlueprint/AnimSet/cAnimation {AnimationID, AnimationName}`:
  named clips scripts and controls use. `AnimationName` is a path without `.ban`.
- Scenery `cAnimSceneryRenderBlueprint::cAutoAnimation`: the first one loops forever. Start time is random
  0..60 s (MSVC LCG `214013·s+2531011`, `((s>>16)&0x7fff)/32768 · 60`). Probability is always 0.
- Cab elements with a non-empty `AnimationName`: lever, notched lever, irregular notched lever, push button,
  `GeometryOutput`, `GeometrySlaveOutput`.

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
Bogie blueprint (`cBogeyBlueprint`) `Axle {Radius, NodeId}`. Each frame the axle node is turned about its own
X axis by `distance / Radius` (`cAxle::vf18` builds the rotation with `Matrix::RotationX`, applied to the node's
current matrix, so the angle accumulates). The bogie's own `Geometry` node is yawed by `cBogey::ApplyYawToNode` (not implemented;
the angle comes from the bogie pose, consist.md rule 9). Bogie `Animation`/`AnimationId` are only set on steam bogies.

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
| `cAxle::vf18` | 0x180c57100 |
| `cBogey::ApplyYawToNode` | 0x180c50400 |
| `Matrix::RotationX` | 0x18079f120 |
| `LoadAnimationFile` | 0x181138630 |

## Open questions
- Wheel spin sign for cars facing backwards, and whether the rotation is applied before or after the node's rest rotation (engine: after).
- Coupling animations (`cCouplingTypeBlueprint.Anim`) not wired.
