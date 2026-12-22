# Consist and followers

Status: draft (bogie and body placement, vehicle numbering); stub for the rest
Related Lua API: GetConsistLength, GetConsistType, SendConsistMessage (specs/lua-api/)
Evidence: static analysis in IDA only (2026-12-20; bogie placement 2026-12-21). Nothing traced. Answers G05 in part: the question "one follower per what?" is
answered for the data model, not for how the physics moves the vehicles.

## Purpose
A consist is a train: an ordered list of rail vehicles on the track. This page records how the game ties a consist to the
network, because the engine has to choose between one follower per vehicle, per bogie, or per wheelset.

## Classes
| Class | Vtable | Slots | Notes |
|---|---|---|---|
| `cConsist` | 0x1812A08E8 | 151 | `RailVehicleManager\cConsist.cpp`. Holds the vehicle list (`getRailVehicles`, `insertRailVehicles`, `Split`, `LoadCargo`), the search path for the dispatcher, and the physics link. Slot names are `vf0`…`vf150` (not named). |
| `cConsistEntityList` | 0x1812A2940 | 36 | The ordered vehicle list: `AddFront`, `AddRear`, `RemoveFront`, `RemoveRear`, `Remove`. Coupling is an add to one end, uncoupling a remove. |
| `cConsistOperations` | 0x18125AF48 | 43 | `ConsistComplete`, `GetNumberOfCabs`; driver-side checks. |
| `cConsistManager` | 0x18129AA18 | 67 | `AttemptUncoupling`, `shutdown`; owns all consists. |
| `cPhysicalConsist` | 0x181293180 | 38 | `PhysicsManager\cPhysicalConsist.cpp`: the consist as the physics sees it; keeps a bogey list. |
| `Network::cConsistFollower` | 0x1812827A8 | 40 | A `cTrackFollower` with `iConsistFollower`: slot 39 (`Move`) calls the base `Move` and adds the distance actually moved (move minus what was left over) to two counters at +136 and +140. 0xA0 bytes. |

## Behaviour
1. **A rail vehicle has exactly two followers** (`cRailVehicle::setFollowersCount` asserts `kRailVehicle::FollowerCount == count`, and the
   count is 2). They are the vehicle's front and rear ends along the track, not one per wheelset.
2. **The physics consist keeps one pose per vehicle plus one per bogey.** `cConsist::SyncGeometriesToPhysicsConsist` asserts
   `railVehicleCount + GetBogeyCount() == consistResyncInfo.nPosOris` and reads an array of 4x4 transforms (64 bytes each), one per body
   and per bogey. The vehicle models and the bogey models are placed from these, so **bogeys have their own positions from the physics**,
   separate from the two followers (this is what E10 needs: a pose per bogey, not a pose per vehicle).
3. **The `cConsistFollower` is a consist-level follower**, created by `cTrackNetwork::CreateFollower` with type 3 (type 5 is `cLogicalPassingTrackFollower`, the rest a plain `cTrackFollower`).
   The only caller found that asks for type 3 is `cConsist::SlingshotConsistFollower`: it re-places a consist follower at an end of the consist (front
   or rear, depending on the consist's direction) when the consist's movement or direction needs a fresh one. It is used for the junction and
   path logic, not for placing models.
4. **`cConsist::forceJunctionStates(direction)`** sets the junctions ahead of the consist's end (direction -1 = from the rear end, 1 = from the
   front, using that vehicle's end follower) to the state the consist's path wants; the junction code is in track.md.
5. `cConsist::UpdateCollisionFollowers` keeps a follower at each end of the consist for collision queries.
6. A consist is first put on the track by `cScenarioManager::placeConsistAtSpawn` (0x180CA5A00) → `consist->AddToTrack(ribbon, point, direction, movement)`
   from the spawn point (the property `cSpawnPointProperty`).
7. **Vehicle numbers** come from the `Name` fields in the vehicle's `NumberingList` CSV. The CSV container keeps a usage count per entry. A rail vehicle finds the smallest count, chooses randomly among entries tied at that count, assigns that entry's name as its RV number, then increments its count. This balances use across the list while randomizing which number is used next. An empty list has no number to assign.

## Placing bogies and bodies (E10)

*Static (IDA, 2026-12-21).* How each vehicle's body and bogies get their pose on the track. Nothing traced or eyeballed.

### Data
| Field | File | Meaning |
|---|---|---|
| `BogeyPivotX` | vehicle blueprint, `RailVehicleComponent/Bogey` | metres forward of the vehicle origin; `cBogey` +8 (`GetPivot` / `SetPivot`) |
| `BogeyPivotY` | same | read with X (+12); **not used** by either pose path below |
| `HorizontalOffset` | bogie blueprint, `Axle` | metres forward of the bogie centre, per axle |
| `PivotOffset/HorizontalOffset` | bogie blueprint, first `PivotOffset` entry | metres forward of the bogie centre where the body rests; `cBogey` +224 (`GetPivotOffset`); 0 if none. `VerticalOffset` not used here |
| `Geometry` | bogie blueprint | name of the bogie's model node (+152); its node index (+168) is found in `cBogey::Setup`, -1 if missing |
| `CollisionCentreX/Y`, `CollisionWidth/Height/Length` | vehicle blueprint | blueprint +376/+380/+384/+388/+392; the chase camera uses them (camera-input.md) |

### Order
7. **Bogies are kept front first.** `cRailVehicle::InsertBogeyByPivot` puts each new bogie before the first one with a smaller
   `BogeyPivotX`, so the list is in descending pivot order whatever the file order. Axles inside a bogie are kept the same way,
   descending `HorizontalOffset` (`cBogey::vf18`): first axle = front, last = rear.

### Two pose paths
8. **While the vehicle is in the physics consist** (PhysX 2: body and bogies are rigid bodies resting on kinematic wheel supports),
   `cConsist::SyncGeometriesToPhysicsConsist` gets one 4x4 pose per bogie (first in the array) and one per vehicle (after the
   bogies). Each frame the body pose is blended between the previous and current physics step: position by straight lerp,
   rotation by shortest-path quaternion slerp, fraction = how far the frame is into the next fixed step. Bogie poses are not blended.
   - Body: `cRailVehicle::SetPoseFromPhysics` places the model at the physics pose moved back by two body offsets
     (vehicle +240 along forward, +244 along up; where these come from is not traced).
   - Bogie: `cBogey::SetPoseFromPhysics` yaws the bogie's `Geometry` node by the signed angle between the body's forward and
     the bogie's physics forward, only if it exceeds 0.005 rad.
   - Wheel supports: `cPhysicalConsist::SetWheelSupportFromTrack` puts each axle's kinematic support at that axle's own track
     follower: forward = track tangent, rolled by the track's cant (negated when the follower faces against the ribbon).
     `physWheel_checkOffTrack` flags the vehicle for resync when the support is more than 0.5 m sideways from the follower.
9. **Geometric path** (`cRailVehicle::CalculateWorldPosition`, slot 75; callers are virtual and not traced, probably vehicles
   not in a physics consist). It needs no physics and is the one to copy:

   **Bogie** (`cBogey::CalculateWorldPosition`, slot 36). Let `a_f`, `a_r` be the world positions of the first and last axle's
   track followers (track centre line), `o_r` the last axle's `HorizontalOffset`, `c_f`, `c_r` their cant angles (sign as rule 8).
   - Needs at least 2 axles; with fewer, the bogie keeps its last pose and counts as a success.
   - Forward `d = (a_f − a_r) / |a_f − a_r|`; fails if the two coincide.
   - Right = the horizontal unit vector `(d_z, 0, −d_x)/|…|`; up completes the frame; then the frame is rolled about `d` by
     `φ = (c_f + c_r) / 2`.
   - Centre `c = a_r − o_r·d`, plus `0.00875 m` on Y (`(0.01 + 0.025)/4`, two physics-manager constants).
   - Yaw relative to the body: `ψ = ±acos(d · F)`, `F` the body's current forward, sign of `d_x·F_z − d_z·F_x`. Stored at +180.
   - `cBogey::ApplyYawToNode`: if `|ψ| > 0.001` and the `Geometry` node exists, that node's local matrix is set to a pure
     rotation by `ψ` about the vertical axis (replaced, not accumulated).

   **Body.** First every bogie runs the above; if any fails, the body fails (keeps its old pose).
   - No bogies: fails.
   - One bogie: the body takes the bogie's frame; origin = bogie centre − `BogeyPivotX`·(bogie forward).
   - Two or more: use the first (front) and last (rear) bogie only. With `c_i`, `F_i`, `U_i` the bogie centre, forward and up,
     `k_i` its `PivotOffset`, `p_0` the front bogie's `BogeyPivotX`:
     `P_f = c_0 + k_0·F_0`, `P_r = c_n + k_n·F_n`, `D = (P_f − P_r)/|P_f − P_r|`; fails if `|P_f − P_r| < 0.1 m`.
     Right `R = (U_0 × D)/|U_0 × D|` (roll comes from the front bogie only), up `U = D × R`,
     origin `O = P_f − (p_0 + k_0)·D`.
   - The model matrix is only rewritten if an element changed by more than 1e-4.
   - So the model origin sits at railhead height (+0.00875 m), and `BogeyPivotY` plays no part.

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| 7 | `cRailVehicle::InsertBogeyByPivot` | 0x180C0EBF0 | Sorted insert by `BogeyPivotX`. |
| 7 | `cRailVehicle_CreateBogeys` | 0x180C09E20 | Blueprint list (32-byte entries: id, pivot X/Y at +24), creates each `cBogey`. |
| 7 | `cBogey::SetBlueprint` | 0x180C4E370 | `Geometry`, `Animation`, `Powered` (+228), first `PivotOffset` (+224). |
| 7 | `cBogey::vf18` | 0x180C4E890 | Axle sorted insert. |
| 8 | `cConsist::SyncGeometriesToPhysicsConsist` | 0x180C305C0 | Pose array layout, blend. |
| 8 | `cRailVehicle::SetPoseFromPhysics` / `SetBogeyPoseFromPhysics` | 0x180C0A630 / 0x180C0A890 | |
| 8 | `cBogey::SetPoseFromPhysics` | 0x180C4FCC0 | 0.005 rad threshold. |
| 8 | `cPhysicalConsist_update` | 0x180B60C00 | Per vehicle, bogie, axle: fills the wheel records. |
| 8 | `cPhysicalConsist::SetWheelSupportFromTrack` | 0x180B651B0 | Support frame from the follower. |
| 8 | `physWheel_checkOffTrack` | 0x180B661D0 | 0.5 m test. |
| 9 | `cBogey::CalculateWorldPosition` | 0x180C50B70 | Bogie pose from axles, yaw +180. |
| 9 | `cBogey::ApplyYawToNode` | 0x180C50400 | Node yaw. |
| 9 | `cRailVehicle::CalculateWorldPosition` | 0x180C0F880 | Body pose from bogies. |
| 9 | `cBogey::GetPivot` / `GetPivotOffset` | 0x180C4E4F0 / 0x180C4E510 | +8 / +224. |
| 9 | `cPhysicsManager::vf21` / `vf22` | 0x180B5B1D0 / 0x180B5B1E0 | 0.01, 0.025. |
| 1 | `cRailVehicle::setFollowersCount` | 0x180C13410 | Asserts the count is 2. |
| 2 | `cConsist::SyncGeometriesToPhysicsConsist` | 0x180C305C0 | The pose array. |
| 3 | `cTrackNetwork::CreateFollower` | 0x180ABBEF0 | Follower factory (type 3, 5). |
| 3 | `cConsist::SlingshotConsistFollower` | 0x180C326A0 | |
| 3 | `cConsistFollower::Move` | 0x180B47240 | Slot 39. |
| 4 | `cConsist::forceJunctionStates` | 0x180C31D60 | |
| 5 | `cConsist::UpdateCollisionFollowers` | 0x180C2E780 | |
| 6 | `cScenarioManager::placeConsistAtSpawn` | 0x180CA5A00 | |
| 7 | `cRailVehicle::vf7_o8` | 0x180C058D0 | Loads/caches the NumberingList CSV container, chooses a random least-used row, assigns its `Name`, and increments that row's use count. |

## Engine notes
The engine has no rigid-body physics, so build E10 on rule 9 (the game's own non-physics path): put a track follower at each
axle, at the vehicle's track distance plus `BogeyPivotX + HorizontalOffset` (flipped for a reversed vehicle), then derive
bogie and body poses as rule 9 says. With rigid spacing this matches what PhysX settles to on track, except for suspension
movement. Body roll comes from the front bogie's cant only.

## Open questions
- How the axle followers are first placed and then moved each step (rule 9 assumes rigid spacing from the vehicle's position;
  the code that moves them with the PhysX bodies is not read).
- Where the body offsets at vehicle +240 / +244 (rule 8) come from.
- Which callers use the geometric path (rule 9) and when.
- Where the two vehicle followers are (end buffers, or the bogey pivots)?
- Coupling and uncoupling: what `AttemptUncoupling` checks, and how the lists and the physics consist are joined.
- Reversing: whether the consist flips its direction flag or its vehicle order.
- What the two counters at +136 / +140 of `cConsistFollower` are (probably distance moved forward and in total).
