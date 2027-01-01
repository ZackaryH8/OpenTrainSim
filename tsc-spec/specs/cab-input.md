# Cab mouse input (clickable and draggable cab items)

Status: draft (*static*: IDA only, no capture yet)
Related Lua API: [OnControlValueChange](lua-api/OnControlValueChange.md), [SetControlValue](lua-api/SetControlValue.md)
Related specs: [controls.md](controls.md) (values, targets, notches, difficulty, locking), [animation.md](animation.md) (cab clips)
Evidence: IDA, `GameManagerVC64.dll` (build in `tools/hook/src/game.rs`). No trace yet.

## Purpose
In the cab view the player can point at a lever, switch or button in the cab model. The cursor
becomes an open hand and a tooltip names the control. A left click presses buttons and flips
switches. A left drag moves levers. Letting go settles a lever into its notch.

## Inputs

Per cab element (blueprint `cControlContainerBlueprint::cInterior*`, listed in
`formats/bin-class-dictionary.md`). Only elements that take input count: `cInteriorLever`,
`cInteriorNotchedLever`, `cInteriorIrregularNotchedLever`, `cInteriorPushButton`,
`cInteriorDuoSwitch`, `cInteriorTriSwitch`, `cInteriorMultiRefLever`. Display-only elements
(`GeometryOutput`, `GeometrySlaveOutput`, `VisibilityObject`, `OutputDisplay`) can't be picked.

| Input | Units | Range | Source |
|---|---|---|---|
| Control | name | | the `cControlValue` the element belongs to (`ControlName`) |
| Pick node | node name | | `PickTransformName` |
| Movement type | enum | see below | `MovementType` |
| Drag speed limit | share of the control's range per second | 0 and up | `AnalogInputSensitivity` |
| Key/button speed | value units per second | 0 and up | `DigitalInputSensitivity` (controls.md rule 4) |
| Difficulty | StopGo, StopGoOnly, Intermediate, Expert | | `DifficultyType` (controls.md rule 13) |
| Cursor position | pixels, x right, y down | window | the window's mouse messages |
| Hover text | text | | the control's `LocalisedControlName`, `BriefDescription`, `DetailedDescription` |

`MovementType` (`cInternalInteriorGeometryInput::eMovementType`):

| Value | Name | What the mouse does |
|---|---|---|
| 1 | `MoveLeftRight` | drag; moving right raises the value |
| 2 | `MoveRightLeft` | drag; moving left raises the value |
| 3 | `MoveUpDown` | drag; moving up raises the value (see rule 7) |
| 4 | `MoveDownUp` | drag; moving down raises the value |
| 5 | `PushButton` | press toggles the control; on release one with `AutoRelease` springs back |
| 6 | `PushAndHoldButton` | held: goes to the maximum; released: goes back to the minimum |

## Outputs

| Output | Units | Range | Consumer |
|---|---|---|---|
| Control value (drag) | control's own | minimum to maximum | written directly, see rule 9 |
| Control target (click, release) | control's own | minimum to maximum | moved by the normal control movement (controls.md rules 4, 6) |
| Cursor | cursor index | 0 arrow, 13 open hand, 14 closed hand | `kWin::cGameCursor` |
| Tooltip | text | | the hover text, shown next to the cursor |

Cursor files (`kWin::cGameCursor::cGameCursor`): index 0 is the Windows arrow; 13
`data\cursors\cursor_handopen.ani`; 14 `data\cursors\cursor_handclose.ani`.

## Behaviour

### Screen position and pick ray
1. Every mouse message is turned into a screen position from 0 to 1, with `v` pointing up:
   `u = x / W`, `v = 1 − y / H`. `W`, `H` are the window size in pixels.
2. The active camera turns `(u, v)` into a world direction, which is then normalised. The ray
   starts at the translation of the second matrix the vehicle hands to the controls
   (`SetCabTransforms`, stored at +0x180, its translation at +0x1B0). That is taken to be the
   camera position (*guess*: the code that passes the matrix is not followed; see Open questions).
   The ray is 50 units long (*guess* about the meaning of the two 50.0 values in the ray).
3. The ray is tested against the cab interior model in its current pose: the model's world matrix
   (the first `SetCabTransforms` matrix) and the animated node matrices, so the levers are hit where
   they are drawn now. The hit gives a node of the model. No hit, or a hit without a node, means
   nothing is picked. What is tested (the ray is its own visitor of the model's scene graph):
   - The **nearest** hit counts, from **either side** of a triangle. No material or shader is left
     out: `Invisible` and shadow surfaces are tested too.
   - At each level-of-detail node only the **last** child that has a distance (the coarsest level) is
     tested, plus the children past the distances, whatever the camera distance.
   - Parts hidden at run time (`cInteriorVisibilityObject`) are **still hit**: hiding sets a per-node
     flag that drawing reads and the ray does not.
   - Skipped: what is below a material with `Collidable` false, and geometry whose `NamedObject` has it false
     (properties of both, true unless stored; they set bit 2 of the flags, which the ray's visitor asks for). Of the
     installed loose models 19 store it, among them the Class 166 and BR 101 cabs, always as true.
     Models in XML form have `StartNoncollidable` instead. A material *named* `NONCOLLIDABLE` is not skipped: the
     XML reader compares that word with the `CollisionSurface` text, which nothing fills in.
   - Only the cab interior model is tested, never the models of children (0x180bac9c0, 0x180baf060).
   - A model with a collision scene graph would be tested against that instead of the drawn one.
     No installed loose-file cab has a `cHcSGCollisionNode`.
4. The node's name is compared with `PickTransformName` of each input element, in blueprint order.
   The match is exact and case-sensitive. The first match decides. If its control
   (looked up by `ControlName`) is enabled, that element is used. Otherwise the search goes on to the next element with
   the same pick name.
5. **Enabled** means: the control is active, it is not locked (`LockControl`), and the element's
   `DifficultyType` allows the player's difficulty (controls.md rule 13). A locked control can still
   be hovered (rule 13 below) but not grabbed.

### Pressing the left button
6. Mouse input reaches the cab only if the player drives a vehicle with a cab and the camera is
   the cab camera. The vehicle is the one whose cab the player is in: if the player sits at the
   other cab end, the controls of the vehicle at that end are used.
7. On press, rules 1-4 pick an element. Then, by `MovementType`:
   - 1-4 (levers): the element is **grabbed**. Any movement already under way (a held key)
     stops: the control's movement flag is cleared, so the value stays where it is. `(u, v)` is
     remembered as the drag start.
   - 5 (`PushButton`): the control is toggled exactly as by the toggle key (controls.md rule 11a):
     target = maximum if the target equals the minimum, else minimum. The value then moves at
     `DigitalInputSensitivity` and passes through `OnControlValueChange` (controls.md rules 4, 6).
     It is held like the others (+0x2A0 is set for every type, +0x2B1 for types 5 and 6), so rule 12 applies to it.
   - 6 (`PushAndHoldButton`): the element is grabbed, and the target is set to the control's maximum
     with the movement flag raised.
8. If a node matched some element's pick name, the click belongs to the cab, even if no control
   was enabled. Otherwise it goes on to the world (scenario objects, couplings and so on, not
   covered here). After a cab click the cursor is the closed hand (14) if an element is grabbed,
   else the arrow (0).

### Dragging
9. While a lever is grabbed, each mouse-move message moves it. With `(u₀, v₀)` the position at the
   previous message (or the press):
   - `Δu = 20·(u − u₀)`, `Δv = 20·(v − v₀)`; then `(u₀, v₀) ← (u, v)`. If both are 0 nothing happens.
   - Each is limited to `±L`, with `L = dt · AnalogInputSensitivity`, where `dt` is the time step of
     the last controls update (the same capped step as in controls.md rule 4). The limit applies to
     each message on its own.
   - The movement `d` is `Δu` (type 1), `−Δu` (2), `Δv` (3) or `−Δv` (4).
   - The new value is `v_new = value + d · (max − min)`, limited to `[min, max]`.
   - It is written **directly**: the value and its ratio are stored and the linked outputs are
     updated (exterior animations, `cInteriorMultiRefLever` references; controls.md rule 12).
     `OnControlValueChange` is **not** called and the target is not touched (*static*, check with a trace).
   - The enabled test of rule 5 runs on every message. A control that gets locked mid-drag stops
     moving but stays grabbed.
10. So `AnalogInputSensitivity` is a speed limit in shares of the range per second. The factor 20
    means a mouse movement of 1/20 of the window covers the whole range if the limit allows it.
    Notches are ignored while dragging.
11. While a lever is dragged, the cursor is the closed hand (14). A held button (types 5 and 6) is not dragged:
    `CabMouseDrag` answers no for it, so mouse moves go on to rule 13 (0x180ef7310). The closed hand its press set
    lasts until the first move.

### Letting go
12. On release of the left button, the grabbed element is let go and nothing is grabbed any more:
    - The control gets the normal stop action (`cEngineSimCabControls::StopControl`, controls.md
      rules 9-11): a lever that rests in notches moves to the nearest notch at
      `DigitalInputSensitivity`, through `OnControlValueChange`. Other levers stay where they are.
    - `PushButton`: the stop action is all: with `AutoRelease` it goes back to its minimum, so every click presses it
      again; without, it goes on to where the press sent it (controls.md rule 11).
    - `PushAndHoldButton`: after the stop action, the target is set to the control's minimum and the
      movement flag raised, so it springs back whatever its `AutoRelease` setting.
    - Release with nothing grabbed does nothing.

### Hovering
13. While no lever is grabbed, each mouse move runs rules 1-4 without the enabled test. If a node
    matches an element whose control exists, the hover text is the first non-empty one of:
    the control's `LocalisedControlName` in the current language, the same string's second form
    (*guess*: the fallback language), `BriefDescription`, `DetailedDescription`. `ControlName` is
    never shown.
14. A non-empty hover text is shown as the tooltip, and the cursor becomes the open hand (13).
    Otherwise the cursor is the arrow (0).
15. In one input state (`iInputModule` slot +208, *guess*: mouse-look, right button held) mouse
    moves are not passed to the cab and the cursor is the arrow.

## Timing
- Mouse messages are handled as they arrive from the window queue, between frames. Several moves
  in one frame each get their own `±L` limit.
- `dt` for the drag limit is stored by the controls update (`AdvanceControls`) of the previous frame.
- Movement started by a click or a release (rules 7, 12) runs in the next controls update, after the
  scripts' `Update` (controls.md, Timing).

## Edge cases
- Many cabs have several levels of detail (Class 47, HST, Class 37, Class 166): a lever missing from
  the coarsest level can't be picked.
- Small buttons have hit boxes that are never drawn (material shader `Invisible`): in the Class 166 cab
  `sander`, `startup` and `dra_button` (seen in the model files). They have to be tested by the pick.
- An element's movement type need not match its kind: the Class 166 horn is a `MoveUpDown` lever.
- Elements with an empty `PickTransformName` are common and can't be picked.
- First frame of a scenario: `dt` is 0 until the first controls update, so a drag does nothing.
- `AnalogInputSensitivity` 0: levers can't be dragged; they can still be grabbed and released (and
  so snap to a notch).
- A control whose maximum is not above its minimum: `d · (max − min)` is 0 or negative; the value is
  then limited as in controls.md rule 1.
- Two elements with the same `PickTransformName` (e.g. one node used by two difficulty levels):
  the first enabled one wins (rule 4).
- A node that isn't an element's pick node, e.g. the cab body: the click goes to the world.
- The player's control is moved by the mouse but the script never hears of it (rule 9). A script that keeps its own copy
  of a lever in `OnControlValueChange` sees only the final notch move. Scripts that read
  `GetControlValue` in `Update` see every change.

## IDA references

| Rule | Function | Address | What is there |
|---|---|---|---|
| 1, 7, 8 | `kWin::cScreenDriveInternal::OnLButtonDown` | 0x180ef6e70 | `(u, v)`, camera ray (camera slot +344), calls `CabMouseDown` (+0xF8), cursor 14/0 (cursor manager slot +128), world pick on miss |
| 9, 11, 13-15 | `kWin::cScreenDriveInternal::OnMouseMove` | 0x180ef7310 | `CabMouseDrag` (+0x100) or `GetCabHoverText` (+0x208); tooltip; cursors 13/14/0 |
| 12 | `kWin::cScreenDriveInternal::OnLButtonUp` | 0x180ef7270 | `CabMouseUp` (+0x108). `vf83` (0x180ef6d90) also calls it |
| 6 | `GetPlayerCabControlContainer` | 0x180d8fcc0 | the player's vehicle; other cab end via container slot +504 |
| 2-4, 7, 8 | `cControlContainer::CabMouseDown` | 0x180bac9c0 | ray (origin +0x1B0, length 50), node-name match, enabled test, the three branches; grabbed element +0x2A0, flags +0x2B0 (drag) / +0x2B1 (button), last `(u, v)` +0x2A8 / +0x2AC |
| 9-10 | `cControlContainer::CabMouseDrag` | 0x180bacf00 | ×20, clamp to `dt`·sensitivity (element +0x0C), axis and sign by movement type (element +0x08) |
| 12 | `cControlContainer::CabMouseUp` | 0x180bad1a0 | `StopControl`, then `PushAndHoldButton` target = minimum |
| 13 | `cControlContainer::GetCabHoverText` | 0x180baf060 | same pick, no enabled test; text fallbacks |
| - | `cControlContainer::GetGrabbedNodeName` | 0x180bad2b0 | `PickTransformName` of the grabbed element, or empty |
| 3 | `cHcGeometry::CollideRay` | 0x18075d830 | builds the ray's context: LOD override -1; uses the collision graph if there is one |
| 3 | `cHcCollisionRay::InitVisitTable` | 0x18076a060 | the ray's own handlers for bounding volumes and LOD nodes |
| 3 | `cHcCollisionRay::VisitLODSelector` | 0x18076c1e0 | skips every level but the override, by default the last |
| 3 | `cHcCollisionRay::RecordHit` | 0x18076c520 | shortens the ray to the hit (flag +100); back-face test off (flag +101) |
| 3 | `cHcSGNodeMaterial::vf8`, `cHcGeometryNode::vf8` | 0x18076ef40, 0x18076d430 | the noncollidable flags; material +48 bit 2, named object +32 bit 2 |
| 3 | `cHcAnimatedMaterial::LoadFromXml` | 0x1807735a0 | where the material flag is set from XML |
| 3 | `Collidable` setters | 0x180756c30, 0x1807584d0 | the flag of a material (+0x30) and a named object (+0x20) |
| 3 | `cHcSGNodeMaterial::vf8`, `cHcGeometryNode::vf8` | 0x18076ef40, 0x18076d430 | whether the ray goes on |
| 3 | `cHcGeometry::SetTransformVisible` | 0x180761470 | visibility bytes at +136; drawing only |
| 2-3 | `cControlContainer::SetCabTransforms` | 0x180bac4a0 | container slot +200; model matrix at +0x140, ray matrix at +0x180 |
| 9 | `cControlContainer::AdvanceControls` | 0x180bab940 | stores `dt` at +0x2B8, then advances moving controls |
| 5 | `cControlContainer::cChildControl::IsEnabled` | 0x180bb2a60 | active (+0x1C), locked (+0x1D), difficulty |
| 9 | `cControlContainer::cChildControl::SetValue` | 0x180bb20e0 | child slot +0x20: limit, ratio, exterior animations, MultiRef references |
| 7, 12 | `cControlContainer::cChildControl::NotifyValueChange` | 0x180bb2e70 | `OnControlValueChange(name, 0, v)`; `SetValue` if the script has none or fails. Used by `Advance`, not by the drag |
| - | `cControlContainer::NotifyControlValue` | 0x180bad4d0 | container slot +328: the same, by control name |
| - | `cControlContainer::cChildControl::GetValue` / `GetDefault` / `GetRatio` | 0x180b8abd0 / 0x180b8abe0 / 0x180b8abc0 | child slots +8 / +16 / +24 |
| Outputs | `kWin::cGameCursor::cGameCursor` | 0x180dc5cd0 | cursor index → `.ani` file |
| Inputs | `eMovementType` enum table | 0x1816208e0 | names and values 1-6 |

`cControlValue` offsets used for the hover text: `ControlName` +0x08, `BriefDescription` +0x20,
`LocalisedControlName` +0x28, `DetailedDescription` +0xA0, minimum +0x14, maximum +0x18, default +0x10.
The element (as `cInternalInteriorGeometryInput`): `PickTransformName` +0x00, `MovementType` +0x08,
`AnalogInputSensitivity` +0x0C, `DigitalInputSensitivity` +0x10.

## Open questions
- Does a mouse drag really skip `OnControlValueChange`? Capture a drag of the Class 166 throttle and count the
  callbacks (`tq track ... OnControlValueChange`) against the value changes.
- Ray origin: who calls `SetCabTransforms` with which matrices (`cRailVehicle::SetPoseFromPhysics` calls
  a slot +200 on its component +0x140; not confirmed to be the control container), and is the origin the camera?
- Skinned cab geometry is tested by its own visitor (0x180789180), not followed.
- `vf83` (0x180ef6d90): which message is it (another button up)? What it forwards to (`qword_1823CC1F8` slot +664) is not followed.
- The gates before a press: a flag at +12 of singleton 256's slot +368 result, and singleton 378 slot +160
  (probably pause and an open dialog). Not identified.
- Analogue devices (`AnalogInputSensitivity` for joysticks/RailDriver) are not covered here.
