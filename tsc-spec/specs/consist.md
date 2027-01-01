# Consist and followers

Status: draft (bogie and body placement, follower movement, coupling, uncoupling, collisions, reversing, vehicle numbering)
Related Lua API: GetConsistLength, GetConsistType, SendConsistMessage (specs/lua-api/)
Evidence: static analysis in IDA only (2026-12-20; bogie placement 2026-12-21; movement, coupling and reversing 2026-12-25; uncoupling, collisions and what the player does 2026-12-26). Nothing traced.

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
   from the spawn point (the property `cSpawnPointProperty`). The spawn component's `SpawnPointOffset` (`Network::eSpawnPointOffset`,
   table at 0x18167B548: `eSpawnPointOffsetBack` 0, `...Front` 1, `...Middle` 2) says which part of the train stands on the point. Back:
   the rear, so the train runs ahead of it the way the point faces (King's Lynn's terminus spawn is 6 m from the buffers, facing out). Front:
   the front. Middle: half the length on each side. So the front is put 0 (Front), half (Middle) or all (Back) of the
   train's length ahead of the point. Then, if the track ends ahead of that, the front is moved back to 5 m short of the
   end; else if the track ends within the train behind it, it is moved forward until the rear is 5 m from that end. If
   the train does not then fit, nothing is spawned.
7. **Vehicle numbers** come from the `Name` fields in the vehicle's `NumberingList` CSV. The CSV container keeps a usage count per entry. A rail vehicle finds the smallest count, chooses randomly among entries tied at that count, assigns that entry's name as its RV number, then increments its count. This balances use across the list while randomizing which number is used next. An empty list has no number to assign.
8. **Consist and fragment blueprints** (IDA, Q23). A blueprint entry is 32 bytes: three name strings (blueprint ID: provider, product, name) and a `Flipped` flag at +24. Adding a blueprint (`cConsist::AddFragmentOrConsistBlueprint`, 0x180c3acc0, from `cConsist::AddBlueprintInstance`, 0x180c3b840) works on a flip value `f = parent flip XOR the entry's own Flipped`. A vehicle gets `SetFlipped(f)`. A fragment or nested consist blueprint with `f` set is walked from its **last entry to its first**, each child getting parent flip 1; with `f` clear it is walked first to last with parent flip 0. So a flipped fragment is the same cars turned end for end: the order reverses and each car's own flag toggles. Nested fragments compose by XOR. A blueprint that already appears in the stack is refused (cycle check, `bpStack`).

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
| `CollisionCentreX/Y`, `CollisionWidth/Height/Length` | vehicle blueprint | blueprint +376/+380/+384/+388/+392; the chase camera uses them (camera-input.md); `CollisionCentreX` (the box's offset along the vehicle, Z) is also added to the Z of the cab and passenger camera eye (`cRailVehicle::GetCollisionCentre` 0x180c04b60, read by `cCabCameraUpdate` 0x180984700) |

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
     (`CollisionCentreX` along forward, `CollisionCentreY` along up: the body's own origin is the middle of its box).
   - Bogie: `cBogey::SetPoseFromPhysics` yaws the bogie's `Geometry` node by the signed angle between the body's forward and
     the bogie's physics forward, only if it exceeds 0.005 rad.
   - Wheel supports: `cPhysicalConsist::SetWheelSupportFromTrack` puts each axle's kinematic support at that axle's own track
     follower: forward = track tangent, rolled by the track's cant (negated when the follower faces against the ribbon).
     The followers themselves are moved by rule 10.
9. **Geometric path** (`cRailVehicle::CalculateWorldPosition`, slot 75; callers are virtual and not traced, probably vehicles
   not in a physics consist; see rule 11). It needs no physics and is the one to copy:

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

## Moving the followers

*Static (IDA, 2026-12-25).*

10. **In the physics consist** the track follows the wheels, not the other way round. Each physics step, for every bogie and then
    every axle, with `p` the position PhysX gave it, `f` its follower's position and `t` the follower's tangent:
    - the follower moves by `s = (p − f) · t` along the track;
    - the vehicle is flagged off the track if `|(p_x − f_x)·t_z − (p_z − f_z)·t_x| > 0.5 m`, or if more than 1 m of `s` was left over
      because the track ended.
    The axle's support (rule 8) is then put at the moved follower. So axles are **not** kept at exactly rigid spacing along the
    track; they track the rigid bodies, and on a curve the arc between two axles is slightly longer than the chord.
    So a train's speed over the ground does not depend on how a ribbon is measured. That matters on easements beside a
    clothoid run towards their straight end, whose measure is up to 2% off ([track.md](track.md)). Rule 11 goes by the measure.
    (`moveFollowerToPhysicsPosition`, called by `cPhysicalConsist_update` 0x180B60C00.)
11. **Outside the physics consist** `cConsist::MoveAlongTrack(d)` moves every vehicle by the same `d` (`−d` for a flipped vehicle):
    both end followers, every bogie follower and every axle follower. Any that runs out of track makes the move fail. The poses then
    come from rule 9.
12. **Placing a vehicle**: the front end follower is at the blueprint's `FrontPivotX`, the rear one at `BackPivotX`
    (`BackPivotX − FrontPivotX` along the track from it). So the two vehicle followers are the **coupling pivots**. A bogie's follower
    is at its `BogeyPivotX`, an axle's at the bogie plus `HorizontalOffset`. In the physics consist the end followers afterwards
    move by the distance the first and last axle followers have moved.

## Suspension

*Static (IDA, 2026-12-28).* Nothing traced. Units: tonnes, metres, seconds. World: PhysX 2, gravity −9.81, fixed step
1/60 s, scene parameter `NX_ADAPTIVE_FORCE` 0, skin width left at the SDK's default (0.025).

**Bodies.** (i) One kinematic actor per axle: the support, two boxes 1 × 0.4 × 1 m as rails (inner faces
`WheelGauge/2 − 0.01` either side, tops 0.035 above the track, tilted ±0.001 rad), put at the axle's follower each step
(rules 8, 10, jolts). (ii) One actor per bogie, with four spheres per axle: two of radius `WheelRadius` on the rails,
two of radius 0.2 as flanges. Its origin is `1.5·WheelRadius` above the track. Material: no friction, no restitution.
So a bogie just sits on its supports, 0.01 above the track, held tight both ways. (iii) One actor per car.

| Car actor | Value |
|---|---|
| Origin | `CollisionCentreY` up, `CollisionCentreX` forward of the vehicle's origin |
| Shapes | box `CollisionWidth` × `Height` × `Length`; two upright capsules (r 0.3, h 0.5) under its ends |
| Mass | total mass − half the blueprint `Mass` (0 = 40); inertia from the shapes |
| Centre of mass | `(4·EaseOfDerailment − 2)·CollisionHeight` above the origin (blueprint default 0.4375: ¼ of the height below) |
| Damping | linear 0, angular 0.05; 7 solver iterations (bogie 4) |

The bogies share the other half of the blueprint `Mass` in proportion to `axles · WheelRadius²`.

**Joint** car–bogie (one per bogie, D6, acceleration spring, extrapolation 0.75): anchored at the bogie's
`BogeyPivotX + PivotOffset.HorizontalOffset`, `PivotOffset.VerticalOffset` above the vehicle's origin (about rail height).

| Freedom | Two or more bogies | One bogie |
|---|---|---|
| Vertical, sideways | locked | locked |
| Along | soft limit 0.001 m | soft limit 0.001 m |
| Roll | soft limit 0.0035 rad | soft limit 0.0035 rad |
| Pitch | soft limit 0.0035 rad | locked |
| Yaw | free (limit ±π) | locked |

Every soft limit has spring `SuspensionStiffness` and damper `SuspensionDamping` (defaults 8e9, 6e7, as stock bogies
say). A stiffness of 0 locks roll and pitch. Roll and pitch drives (and yaw) are velocity drives to 0 with force limit
0.05: a little friction.

**What it does.** The weight is some 2 m above the pivots, so it is an inverted pendulum: inside ±0.0035 rad (0.2°) of
the bogies nothing holds it up, and it rests against one stop, the side gravity and the curve push it to, tipping over
when that changes. That and the jolts moving the pivots are the body's motion; vertical movement is only the track's.

**Twisted bogies.** *Measured 2026-12-31 with the game's own `PhysXCore64.dll` (2.8.4) in a test program: the joints as
`buildJoints` sets them, a 36.6 t body, bogies fixed to moving supports instead of standing on wheels. Not the running game.*
Cant follows curvature, so where it runs in over less than the bogie spacing, the bogies are twisted by more than the play
and both stops push. The body then moves smoothly and settles between them; it is never thrown from one to the other.
- One bogie at 0.05 rad, the other level: it rests at 0.028 (front one tilted) or 0.023 (rear one), so about midway. With
  bogies that cannot give at all it is 0.038 or 0.012: the joint made first wins, whatever the springs (8e5 to 8e9, or uneven).
- A twist that builds up over 5 steps turns the body at most 0.005 rad a step, a step or two behind the bogies.
- The roll drives hold a body leaning by 0.001 rad for many seconds; it only creeps towards its stop.

## Ride quality (the jolts)

*Static (IDA, 2026-12-28).* Only the physics path has it: `cPhysicalConsist::SetWheelSupportFromTrack` moves each axle's
support by a bump before the wheels act on it, so it reaches the body, the cab and the head.

* Strength `q` = `LineUnevenness` of the ribbon's `RideQuality` property at the axle (`cTrackRibbon::vf80` 0x180AFD080),
  else `DefaultRideQuality` of the track rules at the ribbon's start (`sub_180AFD240`), else 0 (blueprint constructor).
* `q ≤ 0.01`: nothing. Else `b = N(0.06·x, 0.06·z)·q / 4000`, with `x`, `z` the track position relative to the floating
  origin tile (so the phase changes with the origin). That is `g_FarOriginTile` (0x18171cdd0): after each frame
  `cGraphicsEngine::vf24` hands the active camera to `sub_18090A690`, which takes the camera's tile once the camera is
  nearer to that tile's corner than to the current origin's. Other writers only save and restore it. The table
  repeats every 256 cells (4267 m), which is no multiple of a tile.
* The support moves `2.5·b` metres along **world** X and takes `−0.6·b` radians of roll about the follower's forward,
  turning the same way as the cant after rule 8's sign (it is not negated again): negative lowers the right side.
  The cant itself: [track.md](track.md), "Banking".
* `N` (`sub_181107640`) is 2D Perlin noise: fade `6t⁵ − 15t⁴ + 10t³`, gradients the four diagonals (hash bit 1 negates
  x, bit 0 negates y). Its table (`sub_181107550`, seed 0) is `s ← s·0x19660D + 0x3C6EF35F`, entry `(s >> 4) & 255`,
  256 entries.

## Coupling

*Static (IDA, 2026-12-25). Field names from the blueprint; values from the stock files.*

### Data: `cCouplingConnectionBlueprint`
`Type`, `MinDistance`, `MaxDistance`, `TargetDistance`, `SpringCoefficient`, `Damping`, `MaxForce`, `ManualCoupling`. A coupling has a list.

| Stock coupling | Type | Min–Max (m) | Target | Spring | Damping | Manual |
|---|---|---|---|---|---|---|
| 3-link default, screw | `3link` | 0–0.05 | 0.025 | 0 | 50 | yes |
| 3-link chain | `3link` | 0–0.05 | 0.05 | 0 | 0 | yes |
| 3-link German (all) | `3link` | 0–0.03 | 0.015 | 850 | 800 | yes |
| Buckeye | `buckeye` | 0–0.03 | 0.015 | 850 | 800 | no |
| Buckeye drop-down, 2nd entry | `3link` | 0–0.05 | 0.025 | 750 | 600 | yes |
| Automatic default | `automatic` | 0–0.1 | 0.05 | 50 | 25 | no |
| Automatic inner | `automatic` | 0–0 | 0.025 | 50 | 25 | no |
| Bar | `bar` | 0–0 | 0 | 0 | 0 | no |

`MaxForce` is 3.4e38 (no limit) in all of them.

### Joint
13. **Which connection.** For two facing couplings: the first connection of the first whose `Type` equals, ignoring case, one of the
    second's; its numbers are used. No match: the first coupling's first entry, else the second's first. No entries at all: 0, 0.1, 0.05, no
    spring. An entry that leaves a number out gets the same values (`MaxForce`: no limit). The old stock files `Automatic Coupling.bin`
    and `Buckeye Coupling.bin` have no entries, only fields from an earlier format.
14. **The coupler is a distance joint between the two car bodies**, anchored at the coupling pivots (each anchor is 1 m inside its pivot,
    and 2 m is added to every length to match). Let `x` be the distance between the pivots:
    - `x` is held within `[MinDistance, MaxDistance]` as a hard limit both ways: `Max` is the pulling side, `Min` the buffing side;
    - only if `SpringCoefficient > 0`, a spring and damper pull `x` towards `TargetDistance` (limited to `[Min, Max]`). `Damping` alone
      does nothing;
    - the joint breaks above `min(MaxForce, 4 000 000)`, in kN (the scene is in tonnes, metres and seconds, see physics.md,
      so the spring is in kN/m and the damping in kN·s/m); no real train reaches it. `buildJoints` and `Consist::addToRear` set it alike.
    Only the coupler has slack, so run-in and run-out come from 0–10 cm per coupling.

### When trains couple
15. **Contact.** `cConsistManager::OnConsistContact` gets a pair of consists with the gap `g`, both speeds `v1`, `v2` along the first
    one's direction, and the time to contact. For a gap along the track:
    - coupling is considered if one consist is the player's and is in the physics, `g < 0.1 m`, `|v1|`, `|v2|` and `|v1 − v2|` all `< 2.7 m/s`;
    - otherwise it is a collision if the bodies overlap at a junction, or if `g < 0.5 m` and `|v1 − v2| ≥ 6.75 m/s`;
    - anything between is only a bump.
16. **Compatible?** `CheckCouplingCompatibility` compares the two facing couplings' lists: no common `Type` = no; common and neither side
    `ManualCoupling` = joins by itself; common and either side manual = manual. A missing coupling counts as joining by itself. A
    player option (`GameplayCouplingOverride`, option 5, also set by `-IgnoreCoupling`) accepts any types: the first pair of entries then
    decides between by itself and manual.
17. **Joining.** Candidates (one at each end of the player's train) are cleared every frame before the contacts are looked at; a
    compatible contact sets one. If the two are closing they join at once when the type joins by itself, or when `GameplayAutoCoupling`
    (option 9, also set by `-ManualCoupling`) is on, or when the manager's coupling mode is 1 (`SetCouplingMode`). Otherwise the candidate
    waits for `RequestCoupling`, which is carried out at the manager's next update: the front candidate, or the rear one if there is none.

    | Player's end | Other's end | Turned round (rule 24) | The other's vehicles go |
    |---|---|---|---|
    | front | front | the player's | behind |
    | front | rear | none | in front |
    | rear | front | none | behind |
    | rear | rear | the other's | behind |

    The physics consists are merged with a new joint. Signals get message 11 for both trains before and 10 for the new one after
    (signalling.md). The other consist is removed.
18. **Uncoupling.** The number asked for is that of a vehicle, and the cut is in front of it. Refused if that vehicle's coupling there has
    exactly one connection and it is of type `bar`. The part with the driver stays the same consist; the rest becomes a new one. Both keep
    their speed. Signals get 11 before and 10 after for both parts. A new part with an engine in it gets an AI driver.
    `UncoupleConsist` does the same for AI trains, without the `bar` check.
19. **Several at once.** Requests are kept in a list until the next update. Those behind the driver's vehicle are done from the last to the
    first, then those up to it from the first to the last, each corrected for the vehicles already cut off.
20. **Brakes after a cut.** Every vehicle keeps its own pipe pressures and brake state. Pressures are handed along the train only from the
    driven vehicle (`distributeBrakePipe`, brakes.md), so a part without a driver holds the brake it had. A consist that is not
    in the physics has its brakes set to pipes at 0 and fully on (`setBrakesUnsimulated`).
21. **A broken joint** (`cPhysicsManager::onJointBreak`): in the player's train it asks for an uncoupling there (rule 18, so a `bar` holds
    on paper); any other train is split at once. No installed coupling has a limit (all 31 loose coupling files, 2026-12-26), so it does not
    happen with them.
22. **Collision** (rule 15): the player's consist is marked derailed, takes no more contacts, and the derail screen comes up
    (`RS_TXT_DERAIL_DERAILED`) with a reason: `RS_TXT_DERAIL_` + `AI_COLLISION`, `JUNCTION`, `PLAYER_COLLISION`, `CONSIST_TILT`,
    `PLAYER_DERAIL` or `UNKNOWN`. A click ends the drive (`RS_TXT_DERAIL_CLICK_TO_EXIT`). A scenario fails with the reason
    `TRAINDERAILMENT`. Bodies that overlap where tracks run together collide at any speed.
23. **What the player can do.**
    - Key: input `ManualCouple`, Ctrl+Shift+C, asks for coupling.
    - Mouse, outside the cab: a click on a joint of the player's train asks to uncouple there; on an open end of it, to couple. On a
      train without a driver, an open coupling within √2 m of an end of the player's train also asks to couple. The pointer is
      `cursor_couple.ani` (contextual cursor 4) or `cursor_uncouple.ani` (5).
    - F1 buttons (task-list.md): 6 does what the key does; 7 puts the HUD's track profile in its consist view, where a click on the front
      or rear half of a vehicle cuts in front of or behind it.

### AI coupling jobs
23a. An AI train does its `cConsistOperations` target at the moment it arrives there. `eOperation` is 0 `Default`, 1 `Marshall`,
    2 `AddToFront`, 3 `AddToBack`, 4 `DropOffRailVehicle`. For `Marshall` nothing is done.
23b. **Drop off.** The listed vehicles must all be in the train, side by side, at one end; else nothing happens. The train is cut
    between them and the rest (rule 18, `UncoupleConsist`): the driver's part goes on.
23c. **Add to front or back** (both the same). The consist that holds the first listed vehicle is joined to the train (`CoupleAI`),
    with no test of coupling types or distance. The ends joined are the nearest of the four pairs; the driver's train is the one kept,
    turned round for front to front, and the other turned round for rear to rear. The absorbed consist loses its driver and is
    unregistered; if it was the player's, the driver manager forgets the player's consist (`cConsistManager` slot 13).

## Reversing
24. **`cConsist::Reverse` reverses the vehicle order and toggles every vehicle's flipped flag**, swaps each vehicle's front and rear
    neighbours, then does the same to the physics consist (cars, bogies, joints). Nothing moves on the track. It was found only as part of
    coupling. Driving backwards does not use it: the speed is negative, and the consist keeps the last direction
    (`cConsist` +512: 1 above 0.1 m/s, 2 below −0.1).

## Changing cab
*Static* (IDA).
1. The cabs are counted from the front of the train to its rear: those of each engine that is not disabled and whose
   `NumberOfCabs` is not `eNoCab`. An engine with two gives its front cab first, or its rear one first if it is flipped.
2. `SwitchToNextFrontCab` (Ctrl+=) goes to the cab before, `SwitchToNextRearCab` (Ctrl+-) to the one after, round the ends.
   The HUD's camera button does the same from the cab view only: to the one after, or before in a flipped vehicle.
3. The task list offers it (button 10) below 0.1 m/s if there is more than one cab.
4. `cConsist::MovedToCab` makes that vehicle the driven one. The key moves along only if |speed| < 0.1 m/s.
5. Which way the driver faces decides which way `Reverser` drives (`getDriveDirection`).
6. In a rear cab the camera's place and direction are turned half round the vehicle's middle (x and z negated, π added to the
   yaw). The head-out and external cameras do not follow the end of the vehicle that is driven from.

| Name | Address |
|---|---|
| `cCameraManager::FindCab`, `CountCabs`, `SetCabCamera` (`vf34`) | 0x18091df90, 0x18091d8d0, 0x180918bd0 |
| `cCameraManager_SelectPreviousCab`, `_SelectNextCab` | 0x18091bef0, 0x18091bf70 |
| `cCabCameraUpdate::vf37`, `PlaceCamera` | 0x1809840c0, 0x180984700 |
| `cContextSensitiveMenu::canCycleCab` | 0x180f40cc0 |
| `cConsist::MovedToCab`, `cEngineSimLocoBase::getDriveDirection` | 0x180c27310, 0x180beeb30 |

## Speeds
Readers differ in which speed they take.
- **Vehicle speed** (`+376`): each physics update copies each body's linear velocity to its vehicle
  (`+380`), with the length signed against the vehicle's own front follower. Vehicles facing opposite ways
  have opposite signs. The same vector is sent to the vehicle's sound components (message 4). The copy is
  skipped when physics consist byte `+0x259` is set (meaning not traced).
- **Consist speed**: the velocity of the first car in the list along that car's forward axis. Read through
  the driver, its sign is that of the driven vehicle's facing (which entity is the driven one is inferred).

| Reader | Takes |
|---|---|
| Script `GetSpeed`, engine simulation, HUD speed readout (absolute) | vehicle speed |
| Sound component `Speed`, `AbsoluteSpeed`, `DistanceTravelled` | vehicle speed, magnitude |
| Script `GetAcceleration` | consist speed, mean change over 5 updates |
| HUD line-limit comparison, track monitor, rail joints, bogie curvature gate | consist speed |
| Audio consist `Acceleration` | change of the speed of the vehicle nearest the camera |

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| 7 | `cRailVehicle::GetSpeed` / `GetVelocity` / `SetVelocity` | 0x180C04E80 / 0x180C05390 / 0x180C05260 | Speed at +376 (asserts not NaN), velocity vector at +380. `SetVelocity` stores the vector and sets the speed to its length, negated when it points against the track direction. |
| 7 | `cRailVehicle::GetBogeys` / `SerializeIO` / `QueryInterface` | 0x180C04BC0 / 0x180C0ACC0 / 0x180B8A860 | Bogey list at +184; save/load; GUID interface lookup. |
| 7 | `cRailVehicle::AddBogey` / `GetBogey` / `GetBogeyCount` / `ClearBogeys` | 0x180C090B0 / 0x180C04BF0 / 0x180C04BD0 / 0x180C0A440 | Bogey list at +184 (16-byte entries). `AddBogey` rejects null and duplicates, tells the bogey its owner, appends. |
| 7 | `cRailVehicle::GetFollower` | 0x180C04C90 | Index 0 or 1, from +248 (16-byte stride). Other index: null. |
| 7 | `cRailVehicle::SetRVNumber` / `InitNodeLightsAndNumberText` | 0x180C0C9F0 / 0x180C0C2F0 | Number string at +352 pushed to the `PrimaryText` display. The second also collects the model nodes `_fwdhead`, `_fwdtail`, `_revhead`, `_revtail` into the light-node list at +880. |
| 7 | `cRailVehicle::SetLightChannel` / `SetAllLightChannels` | 0x180C13DE0 / 0x180C05860 | Four channels; for a channel, switches the node flags and light components of the entries tagged with it, on when their value equals the new one (-1 resets). |
| 7 | `cRailVehicle::DestroyBrakeAssembly` / `CreateSimLiteVehicle` | 0x180C0AF80 / 0x180C0C800 | Frees the brake assembly at +128 or +136; creates the sim-lite vehicle at +144. |
| 7 | `cAudioRailVehicle::registerRailVehicle` / `unregisterRailVehicle` | 0x180C0B5D0 / 0x180C0B790 | Named by their own trace strings. |
| 7 | `cRailVehicle::InitExtentsFromBogeys` | 0x180C0E530 | Copies the blueprint's `FrontPivotX/Y` and `BackPivotX/Y` (+360..+372) to +208/+212 and +216/+220, and sets the front/rear overhangs (+224/+232) as pivot X minus first/last bogey pivot minus first/last axle offset. `GetPivotDistance` 0x180C04B40 returns the distance between the two pivot X values; `GetCollisionHeight` 0x180C04AE0 is blueprint +388. Also stores the collision-centre vector (+240). Fails on an empty bogey list. |
| 7 | `cRailVehicle::GetAxle` / `GetAxleCount` / `ContainsBogey` / `SetFollower` | 0x180C0D520 / 0x180C106C0 / 0x180C0E420 / 0x180C13590 | Axles are indexed across all bogeys in order (bogey axle count subtracted per bogey). `SetFollower` takes index 0 or 1. |
| 7 | `cRailVehicle::CalcNodeChainMatrix` | 0x180C0AAD0 | Same node-chain matrix as in `RefreshLightsAndAttachMatrix_o8`, written to the caller's buffer. |
| 7 | `cRailVehicle::UpdatePantographControls` | 0x180C10860 | State at +336 (1 start, 2 lowering, 3 raising), `PantographControl`, `FrontPantographControl`, `RearPantographControl` read from the script. |
| 7 | `cRailVehicle::ApplyLateralSway` / `UpdateCouplingRenderMatrices` | 0x180C10CE0 / 0x180C0E2F0 | Sway: from 10 m/s speed, adds sin(phase) to the matrix X translation, phase step ±(speed/10000+0.001) reversing at ±0.04. `ApplyLateralSway` has no callers (only its unwind record refers to it): the game never runs it. |
| 7 | `cRailVehicle::CallScriptOnConsistMessage` / `GetBlueprintPathString` | 0x180C0D150 / 0x180C0AFF0 | Calls the script's `OnConsistMessage(id, text, id)`; builds `provider\product\blueprint` or `!!UNKNOWN!!`. |
| 7 | `cRailVehicle::InitFromBlueprint_o8` | 0x180C058D0 | Component slot 7, cRailVehicle.cpp. Creates the front/back coupling render objects (+528/+536) and copies their blueprint matrices, builds the two brake assemblies (+120/+128), generates the vehicle GUID (+344) if none is set. |
| 7 | `cRailVehicle::BindEntityInterfaces_o8` | 0x180C06570 | Slot 8. Caches the entity's interfaces (+312, node tree +800, script component +816, +808/+824/+832); +840 set if the script has `OnConsistMessage`. |
| 7 | `cRailVehicle::Teardown_o8` | 0x180C06E00 | Slot 10. Releases the two refs at +240/+256 and decrements a per-name counter from the blueprint's list. |
| 7 | `cRailVehicle::SetConsistManagerRegistered_o8` | 0x180C07090 | Slot 15. Flag adds or removes the vehicle in `iConsistManager` (`iConsistManager::Get`). |
| 7 | `cRailVehicle::RefreshLightsAndAttachMatrix_o8` | 0x180C070E0 | Slot 16. See lights.md. Slots 9 and 19 return true / false. |
| 7 | `cRailVehicle::InsertBogeyByPivot` | 0x180C0EBF0 | Sorted insert by `BogeyPivotX`. |
| 7 | `cRailVehicle_CreateBogeys` | 0x180C09E20 | Blueprint list (32-byte entries: id, pivot X/Y at +24), creates each `cBogey`. |
| 7 | `cBogey::SetBlueprint` | 0x180C4E370 | `Geometry`, `Animation`, `Powered` (+228), first `PivotOffset` (+224). |
| 7 | `cBogey::vf18` | 0x180C4E890 | Axle sorted insert. |
| 8 | `cConsist::SyncGeometriesToPhysicsConsist` | 0x180C305C0 | Pose array layout, blend. |
| 8 | `cRailVehicle::SetPoseFromPhysics` / `SetBogeyPoseFromPhysics` | 0x180C0A630 / 0x180C0A890 | |
| 8 | `cBogey::SetPoseFromPhysics` | 0x180C4FCC0 | 0.005 rad threshold. |
| 8 | `cPhysicalConsist_update` | 0x180B60C00 | Per vehicle, bogie, axle: fills the wheel records. |
| 8 | `cPhysicalConsist::SetWheelSupportFromTrack` | 0x180B651B0 | Support frame from the follower. |
| 10 | `moveFollowerToPhysicsPosition` | 0x180B661D0 | Projection, 0.5 m and 1 m tests. |
| 9 | `cBogey::CalculateWorldPosition` | 0x180C50B70 | Bogie pose from axles, yaw +180. Returns at once (success, pose untouched) when the bogie has fewer than 2 axles, so such a bogie keeps whatever pose it had before. |
| 9 | `cBogey::ApplyYawToNode` | 0x180C50400 | Node yaw. |
| 9 | `cRailVehicle::CalculateWorldPosition` | 0x180C0F880 | Body pose from bogies. |
| 9 | `cBogey::GetPivot` / `GetPivotOffset` | 0x180C4E4F0 / 0x180C4E510 | +8 / +224. |
| Suspension | `physScene_create` / `physConsist_step` / `physWheel_update` | 0x180B668F0 / 0x180B6DBB0 / 0x180B74010 | world and material values; step |
| Suspension | `ConsistCreateInfoBuilder::setupVehicleInfo` / `physVehicle_splitMass` | 0x180B78810 / 0x180B79020 | car values, masses |
| Suspension | `ConsistCreateInfoBuilder::setupBogey` / `setupAxlePositions` / `setupBogeyJoint` | 0x180B77DB0 / 0x180B78230 / 0x180B78540 | bogie values, joint anchors and flags |
| Suspension | `NxWagon::create` / `NxBogey::create` / `NxWagonWheel::vf6` / `NxWagonSphereWheel::vf7` | 0x180B7BDE0 / 0x180B74130 / 0x180B73A60 / 0x180B81560 | actors and shapes |
| Suspension | `ConsistBuilder::buildJoints` | 0x180B7A9E0 | D6 frames (x up, y forward), limits, springs, drives |
| 9 | `cPhysicsManager::vf21` / `vf22` | 0x180B5B1D0 / 0x180B5B1E0 | 0.01, 0.025. |
| 1 | `cRailVehicle::setFollowersCount` | 0x180C13410 | Asserts the count is 2. |
| 2 | `cConsist::SyncGeometriesToPhysicsConsist` | 0x180C305C0 | The pose array. |
| 3 | `cTrackNetwork::CreateFollower` | 0x180ABBEF0 | Follower factory (type 3, 5). |
| 3 | `cConsist::SlingshotConsistFollower` | 0x180C326A0 | |
| 3 | `cConsistFollower::Move` | 0x180B47240 | Slot 39. |
| 4 | `cConsist::forceJunctionStates` | 0x180C31D60 | |
| 5 | `cConsist::UpdateCollisionFollowers` | 0x180C2E780 | |
| 6 | `cScenarioManager::placeConsistAtSpawn` | 0x180CA5A00 | offset read at 0x180CA63E0; 0.5 at 0x18120F8A4, 5 m at 0x18120E390 |
| 6 | `cConsist::AddToTrack` | 0x180C1D8C0 | takes the movement from the point to the front |
| 7 | `cRailVehicle::vf7_o8` | 0x180C058D0 | Loads/caches the NumberingList CSV container, chooses a random least-used row, assigns its `Name`, and increments that row's use count. |

| 11 | `cConsist::MoveAlongTrack` / `cRailVehicle::MoveFollowers` / `cBogey::MoveFollowers` | 0x180C1DB80 / 0x180C07BF0 / 0x180C4F860 | Same distance for all. |
| 12 | `cRailVehicle::PlaceFollowers` / `cConsist::PlaceOnTrack` | 0x180C0EFA0 / 0x180C1D290 | End followers +248/+264; first and last axle followers +280/+296. |
| 12 | `cRailVehicle::vf63` | 0x180C07900 | Moves the end followers by the axle followers' counters (unnamed in the IDB). |
| 13 | `ConsistCreateInfoBuilder::findCouplingConnection` | 0x180B75DD0 | Match and defaults (0x181293C80). |
| 13 | `cCouplingConnectionBlueprint` constructor / `::Create` | 0x1805FB620 / 0x1806065D0 | Values for missing fields. |
| 14 | `ConsistBuilder::buildJoints` / `ConsistCreateInfoBuilder::setupVehiclesAndCouplings` | 0x180B7A9E0 / 0x180B76C50 | 136-byte joint records. |
| 14 | `Consist::addToRear` / `addToFront` / `split` | 0x180B6F470 / 0x180B70220 / 0x180B713E0 | Joining and splitting in the physics. |
| 15 | `cConsistManager::OnConsistContact` / `cConsistContact::initFromGap` | 0x180BC3C30 / 0x180C42CB0 | Thresholds; gap +40, time +52, closing +56. |
| 16 | `cConsistManager::CheckCouplingCompatibility` | 0x180BBDA50 | 0 no, 1 by itself, 2 manual. |
| 17 | `cConsistManager::Couple` / `GetCouplingCandidate` / `RequestCoupling` / `Update` | 0x180BBE4C0 / 0x180BBD9C0 / 0x180BBFE20 / 0x180BC4FB0 | |
| 17 | `cConsistManager::SetCouplingMode` | 0x180BBB7C0 | +216, 1 joins manual types at once |
| 23a | `cDriver::OnDestinationReached`; `cDriverInstructionTarget::eOperation` | 0x1808B17A0 | |
| 23b, 23c | `cDriver::DropOffRailVehicles`, `cDriver::CoupleToRailVehicle`, `cConsistManager::CoupleAI` | 0x1808B93E0, 0x1808B99D0, 0x180BBF670 | |
| 18 | `cConsistManager::AttemptUncoupling` / `UncoupleConsist` / `cConsist::Split` | 0x180BBE8B0 / 0x180BBF480 / 0x180C1B430 | |
| 19 | `cConsistManager::RequestUncoupling` / `HasPendingUncoupling` | 0x180BBFA80 / 0x180BC4290 | |
| 20 | `cConsist::distributeBrakePipe` / `setBrakesUnsimulated` | 0x180C330B0 / 0x180C33570 | |
| 21 | `cPhysicsManager::onJointBreak` | 0x180B5BF90 | |
| 22 | `cConsist::SetDerailed` / `cPhysicalConsist::IsDerailed` / `SetDerailed` / `kWin::cScreenDrive::showDerailScreen` | 0x180C219A0 / 0x180B60990 / 0x180B609A0 / 0x180D94970 | |
| 23 | `cScenarioManager::inGamePlayerPick` / `GetContextualCursorType` / `cConsistManager::FindCouplingByNode` | 0x180C98630 / 0x180C98ED0 / 0x180BBFE50 | |
| 23 | `kWin::cTrackProfile::setConsistViewMode` / `onConsistClick` | 0x180F08660 / 0x180F10E60 | |
| 24 | `cConsist::Reverse` / `cConsistEntityList::Reverse` / `Consist::reverse` | 0x180C1C1A0 / 0x180C54EF0 / 0x180B71090 | |
| Speeds | `cPhysicalConsist_update` / `cRailVehicle::SetVelocity` | 0x180B60C00 / 0x180C05260 | vehicle speed |
| Speeds | `cRailVehicle::Update` | 0x180C07900 | acceleration ring `+416`, result `+436`; mode 32 with a driver only |
| Speeds | `cConsist::GetSpeed_o` / `Consist::GetSpeed` | 0x180C27270 / 0x180B6F090 | consist speed |
| Speeds | `kWin::cHUDControls::Update` | 0x180EFF7D0 | HUD readouts |
| Speeds | `cAudioConsist::vf12` / `findClosestForWholeConsist` | 0x180D2CE40 / 0x180D2DD30 | nearest vehicle (object `+40`) |

## Engine notes
**Suspension.** Bogies stand on their axles as rule 9 (they sit tight on the supports); the car's roll is solved alone
(`physics`, `sway.rs`), driven by the pivots' sideways acceleration and the bogies' roll, and blended between steps.
Both bogies' stops are solved together: where a cant runs in over less than the bogie spacing they are further apart than
the play, and a body stopped by one at a time jumps between them. We put it midway (see "Twisted bogies").
Left out: the 1 mm along, pitch play, the couplers' pull on the bodies, cargo in the friction.

The engine has no rigid-body physics, so build E10 on rule 9 (the game's own non-physics path): put a track follower at each
axle, at the vehicle's track distance plus `BogeyPivotX + HorizontalOffset` (flipped for a reversed vehicle), then derive
bogie and body poses as rule 9 says. With rigid spacing this matches what PhysX settles to on track, except for suspension
movement. Body roll: see "Suspension".

**Coupling.** One speed and position per vehicle along the track is enough: give each coupling its pivot gap `x`, kept in `[Min, Max]`
(inelastic, momentum kept), with an implicit spring and damper. The engine solves all speeds of the train together
(`physics`, `consist/couplers.rs`; joining and cutting in `consist/joining.rs`). This is not how PhysX solves it; check it against a capture. Reuse the thresholds of rule 15 as they are.

## Open questions
- Suspension: capture body roll on straight, curved, canted and rough track, and at a standstill (which side does it rest?).
- Coupling: how much the hard limits bounce or give in PhysX (the solver, not read).
- Coupling: who sets the manager's coupling mode (`SetCouplingMode`, rule 17) is not read.
- Capture to confirm: speeds just before and after coupling, and the pivot gap while pulling and pushing.
- What the two counters at +136 / +140 of `cConsistFollower` are for (both add up the distance moved).
