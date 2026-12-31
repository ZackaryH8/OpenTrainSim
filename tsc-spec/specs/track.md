# Track, routing & junctions

Status: stub (class survey done, G01)
Related Lua API: none yet
Evidence: static analysis in IDA only (2026-12-19). Nothing traced.

## Purpose
A vehicle's position on the track is a *follower*: a ribbon plus a distance along it. Moving a
vehicle means moving its followers; junction state decides which ribbon comes next.

## Class layout (vtables)
Follower classes share one base, `Network::cNetworkFollower`. Its vtable has 39 slots, and almost
all of the logic (slots 6 to 37) is shared. The subclasses override only a few slots.

| Class | Vtable | Differs from base in slots |
|---|---|---|
| `Network::cNetworkFollower` | 0x1812805E8 | (base; slots 0, 1 and 38 are pure virtual) |
| `Network::cTrackFollower` | 0x181280728 | 0, 1, 2, 5, 15, 38 (23 is the base: the earlier table was wrong) |
| `Network::cLogicalPassingTrackFollower` | 0x181280868 | 0, 1, 2, 5, 15, 38 |
| `Network::cRoadFollower` | 0x181281C78 | 0, 1, 2, 5, 15, 38 |
| `Network::cLoftFollower` | 0x181282130 | 0, 1, 2, 5, 15, 38 |

Other vtables: `Network::cTrackRibbon` 0x1812813F8 (91 slots), `Network::cNetworkRibbon` 0x18128DC80 (88),
`Network::cTrackNode` 0x18128F0D0 (41), `Network::cTurnoutPattern` 0x18128B480 (35),
`Network::cTrackNetwork` 0x18127EE40 (49), `Network::cManager` 0x18127D3E8 (25).

## Class survey (G01)
Source: RTTI and vtables in the IDB, 2026-12-20. Slots are counted to the next vtable (small ones are
approximate). Source files come from assert strings, so only the DLL folder is known per class.
`d:\build\CoreRelease\Code\DLLs\…`:

| Folder | Holds | Used by |
|---|---|---|
| `NetworkManager\` | `Network::*` data model, followers, patterns, properties, components, `cDispatcherManager` | runtime (and editor) |
| `Dispatcher\DispatcherV0\` | `Network::cDispatcher`, `cPathFinder`, `cSearchPath`, `cPathFollower`, occupation | linked, not used |
| `Dispatcher\DispatcherV1\` | same file names, namespace `DispatcherV1::` | runtime |
| `Engine\` | `cNetworkRenderer`, `cNetworkGeometry`, `cNetworkBuilder`, junction and sleeper builders | render |

Both dispatchers are built from the same file names. The game uses V1: [dispatcher.md](dispatcher.md).
Interfaces (`i…`) are listed only where a class below needs them.

**Network and manager (runtime)**
| Class | Vtable | Slots | Base / notes |
|---|---|---|---|
| `Network::iManager` / `cManager` | 0x18127D0F8 / 0x18127D3E8 | 25 | `cManager` also renders, takes button input, updates |
| `Network::iNetwork` | 0x18127D268 | 40 | |
| `Network::cNetwork` | 0x18127E6D8 | 47 | base of the networks below; `iUpdateable` |
| `Network::cNetworkUnstreamed` | 0x18127EB08 | 49 | `cNetwork` |
| `Network::cNetworkStreamed` | 0x18127F400 | 50 | `cNetwork` |
| `Network::cTrackNetwork` | 0x18127EDA8 | 18 (49 in the first vtable) | `iTrackNetwork` + `cNetworkUnstreamed`: rails are not streamed |
| `Network::cRoadNetwork` | 0x18127F808 | 4 | `iRoadNetwork` + `cNetworkStreamed` |
| `Network::cLoftNetwork` | 0x18127FB00 | 4 | `iLoftNetwork` + `cNetworkStreamed` |
| `Network::cClipboardNetwork` | 0x18127FDF8 | 4 | `cNetworkUnstreamed`; editor copy and paste |
| `Network::cRibbonContainer` | 0x18127E648 | 17 | `…Unstreamed` 0x18127E968, `…Streamed` 0x18127F100, `…Composite` 0x18127F358, `cRoadRibbonContainer` 0x18127F6A8 |
| `Network::cNetworkFactory` | 0x18127D3B0 | 6 | creates `iNetwork` by id |

**Ribbons and nodes**
| Class | Vtable | Slots | Base |
|---|---|---|---|
| `Network::cNetworkRibbon` | 0x18128DC80 | 88 | `iRibbon` |
| `Network::cNetworkRibbonUnstreamed` | 0x181280DE8 | 91 | `cNetworkRibbon` |
| `Network::cNetworkRibbonStreamed` | 0x181281818 | 88 | `cNetworkRibbon` |
| `Network::cTrackRibbon` | 0x1812813F8 | 91 | `cNetworkRibbonUnstreamed`, `iTrackRibbon` |
| `Network::cRoadRibbon` | 0x181281E10 | 88 | `cNetworkRibbonStreamed`, `iRoadRibbon` |
| `Network::cLoftRibbon` | 0x181282448 | 88 | `cNetworkRibbonStreamed`, `iLoftRibbon` |
| `Network::cNetworkNode` | 0x18128E698 | 39 | `iNode` |
| `Network::cNetworkNodeStreamed` | 0x181290568 | 40 | `cNetworkNode` |
| `Network::cTrackNode` | 0x18128F0D0 | 41 | `cNetworkNodeUnstreamed`, `iTrackNode` (plus a pattern interface) |
| `Network::cRoadNode` / `cLoftNode` | 0x181281B08 / 0x181282298 | 40 | `cNetworkNodeStreamed`, `iRoadNode` / `iLoftNode` |

**Followers** (see the table above): `cNetworkFollower` 39 slots; `cTrackFollower`, `cLogicalPassingTrackFollower`
(a `cTrackFollower`), `cRoadFollower`, `cLoftFollower`. New here: `Network::cConsistFollower`, vtable
0x1812827A8, 40 slots, derives from `cTrackFollower` plus `iConsistFollower`. This is the follower a consist
uses (G05).

**Junction patterns** (a node holds a pattern, which decides the next ribbon: G03)
| Class | Vtable | Slots | Base |
|---|---|---|---|
| `Network::cTrackPattern` | 0x181291778 | 34 | `iTrackPattern`, `iPattern` |
| `Network::cCrossingPattern` | 0x181288A60 | 36 | `cTrackPattern` (no state) |
| `Network::cStatefulTrackPattern` | 0x18128EC60 | 35 | `cTrackPattern`, `iStatefulTrackPattern` |
| `Network::cTurnoutPattern` | 0x18128B480 | 35 | `cStatefulTrackPattern` |
| `Network::cSingleSlipPattern` | 0x181289308 | 35 | `cStatefulTrackPattern` |
| `Network::cDoubleSlipPattern` | 0x181289DF0 | 35 | `cStatefulTrackPattern` |
| `Network::c3WayPattern` | 0x18128BA18 | 35 | `cStatefulTrackPattern` |
| `Network::cFixedNetworkPattern` | 0x18128F6A8 | 31 | `iPattern`, `iTrackPattern`, entity event handler |
| `Network::cTraverserPattern` / `cTurntablePattern` | 0x18128FA48 / 0x181290078 | 31 | `cFixedNetworkPattern`; save classes `cTraverserSave`, `cTurntableSave` |
| `Network::cRoadCornerPattern` / `cRoadTPattern` / `cRoadXPattern` | 0x181290730 / 0x181290BB8 / 0x181290FA0 | 31 | `cFixedNetworkPattern` (roads) |

Save classes (state written to a save, 1 slot each, based on `cStatefulSave`): turnout, single slip, double
slip, 3-way, traverser, turntable.

**Properties** (data on a ribbon range)
- Base: `cProperty` 0x18127D870 (19 slots), `cRangeProperty` 0x18127D780, `cPointProperty` 0x181282A68.
  `cEntityRefNetworkProperty` 0x181282988 holds a reference to a scenery entity.
- Track-network values (5 slots each, `cRangeProperty` + simple value): `cTrackNetworkTrackRule`, `LineType`,
  `SpeedLimit`, `LineDirection`, `Electrification`, `TrackBedRumble`, `SpecialCollision`, `Superelevation`,
  `RideQuality`; also `cSectionGenericProperties` (12), `cSectionRenderProperties`, `cPlatformDescriptorProperty`.
  Created by `cTrackNetworkPropertyFactory`.
- Entity properties (all `cEntityRefNetworkProperty`): `cSignalProperty` (21; also `iSignal`),
  `cSpeedLimitSignProperty`, `cSpawnPointProperty`, `cPlatformGateProperty`, `cHazardProperty`,
  `cLevelCrossingProperty` (+ `cLevelCrossingRoadProperty`), `cObstacleProperty`, `cTrainWashProperty`,
  `cTransferPointProperty`, `cWhistleSignProperty`, `cMilepostProperty`, `cTrackMarkerProperty`,
  `cPortalProperty`, `cStoppingPointProperty`.
- Components that carry them (all `cPropertyContainerComponent`, 22 slots): signal, speed-limit sign, spawn point,
  platform gate, hazard, obstacle, train wash, transfer point, whistle sign, milepost, track marker, stopping point,
  level crossing. Other components: `cNetworkPositionComponent` (an `iPosOri` for a vehicle on the network),
  `cFixedNetworkComponent`, `cMarkerBoardComponent`, `cWireConnectorComponent`, `cGantryComponent`.
- Enumerators and visitors (2 slots; walk a ribbon, network or manager): `cPropertyEnumerator`,
  `cNetworkPropertyEnumerator`, `cDefaultedTrackPropertyEnumerator`, `cPropertyAtDistanceQuery`,
  `cSignalLinkFinder`, `cSignalInitialiser`, `cFindNode`, `cFindNodeByPosition`, `cFindRibbonByCurve`,
  `cRibbonEnumerator`, `cNodeEnumerator`, `cHeightEnumerator`.

**Dispatcher (pathing and occupation; runtime)** — `Network::` (V0) and `DispatcherV1::` have the same classes:
| Class | V0 vtable | V1 vtable | Slots | Role |
|---|---|---|---|---|
| `cDispatcher` | 0x1813DFD68 | 0x1813E3008 | 24 | `iDispatcher`, `iUpdateable`, `iLifetime` |
| `cPathFinder` | 0x1813E0DD0 | 0x1813E3530 | 1 | search for a route |
| `cPathRequest` | 0x1812598C0 | 0x18125A7D0 | 1 | |
| `cPathRequestChain` | 0x181257AB0 | 0x181259C50 | 22 | `iPathRequestChain` |
| `cSearchPath` | 0x181257EB8 | 0x181259E18 | 43 | `iSearchPath`, `iSerializable` |
| `cPathNode` / `cSearchPathNode` | 0x181258388 / 0x1812586C0 | 0x18125A0C0 / 0x18125A158 | 18 | one step of a path |
| `cPathFollower` | 0x181258CF8 | 0x18125A5A0 | 15 | `iPathFollower` |
| `cPathingReport` | 0x1813E07B0 | 0x1813E3420 | 12 | |
| `cPathPropertyBuilder` | 0x1813E0FB8 | 0x1813E3660 | 1 | collects signals and limits along a path |
| `cPathOccupationScheduler` | 0x1813E10D8 | 0x1813E3750 | 1 | |
| `cOccupationBaker` | 0x1813E1438 | 0x1813E3900 | 1 | |
| `cOccupationRangeNode` / `cOccupationEdgeNode` | 0x1813E15C8 / 0x1813E1730 | 0x1813E39F8 / 0x1813E3B00 | 16 | `iOccupationNode` |
| `cOccupancyEnumerator` | 0x1813E2EB0 | 0x1813E3F28 | 2 | |
| `cCompatiblePropertyVisitor`, `cTrackRulePropertyVisitor` | | | 2 | which ribbons a train may use |
`Network::cDispatcherManager` (0x18128D3D0, 9 slots, in `NetworkManager`) owns the dispatcher (`iDispatcherManager`).

**Render and editor (not needed by the simulator)**: `cNetworkRenderer` 0x181263878 (28, in `Engine`),
`cNetworkGeometry`, `cNetworkGeomObject`, `cNetworkBuilder…`, `cDressedJunction` and its Crossing, DoubleSlip,
Turnout, 3Way and SingleSlip kinds (the junction models), `cNetworkWriter` 0x181335B48, `c3DPathViewer` (a
debug view of a path), `cClipboardNetwork`.

## Behaviour (follower, from the shared code)
Follower fields: current ribbon at +8, distance along the ribbon at +24 (float), direction at +28
(1 = forward, 2 = backward), total distance moved at +64, flags at +80.

1. `Move(distance)`: a backward-facing follower negates the distance. The distance is added to the
   position. If the position passes the ribbon length, the excess is kept and the position is
   clamped to the end; below 0 it is clamped to 0 and the (negative) excess is kept.
2. Triggers (`CheckForTriggers`) are checked for the stretch just travelled, before the ribbon is
   changed.
3. At a ribbon end, `AdvanceToNextRibbon` asks the ribbon for the node at that end, and the node picks
   the next ribbon from the direction of travel and the follower. The position becomes 0 on a
   ribbon entered at its start, or the new ribbon's length if entered at its end. When the new ribbon
   is entered from the other end, the direction flips.
4. The loop repeats with the leftover distance until none is left or there is no next ribbon.
   `Move` returns the distance it could not travel (absolute value).
5. `EnumeratePropertiesAhead(distance)` follows the same walk but, instead of moving, reports the
   ribbon properties (speed limits, signals and the like) in the stretch it covers.
6. The position must not be NaN (the game asserts it).

## Follower overrides (G04)
Slots of the follower vtable, by what they do: 0 `AddRef`, 1 `Release` (count at +88; the subclasses only differ in which vtable they write),
2 deleting destructor (releases the object at +96, then the base's ribbon at +8), 5 `QueryInterface` (each subclass answers its own interface
id), 15 `CopyFrom(other)`: the base copies direction (+28) and position (+24); `cTrackFollower` (and the logical-passing and consist followers) also
copies the object at +96. Slot 23 is rule 7 above. Slot 38 (`cTrackFollower`, road, loft): given a network, re-find the follower's ribbon in it (network slot 17),
flip direction if the lookup says so, and return whether a ribbon was found; used after the network has changed. The object at +96 of a track follower is
unidentified (a reference kept across copies).

## Junctions (G03)
Evidence: static analysis in IDA (2026-12-20). Not traced; no Lua call touches this yet.

**Node → next ribbon** (`Network::cTrackNode::GetNextRibbon`, slot 17; called by `AdvanceToNextRibbon` with the ribbon just left,
the end it left by, and the follower's "respects points" flag, rule 7):
1. A node holds a list of connections (ribbon + end, 24 bytes each at +8). `cNetworkNode::GetRibbonIndex` (slot 13)
   gives the index of a ribbon in it, or -1.
2. If the node has a pattern (an `iTrackPattern` at +80, the junction kinds below), the pattern chooses (`getNextRibbon`, pattern slot 6).
   A second object at +32 is asked if there is no pattern: unidentified (open).
3. With no pattern and exactly 2 connections the next ribbon is the other one (the loop skips the connection that is
   the ribbon and end it arrived by).
4. With no pattern and any other count, there is no next ribbon: a node with 1 connection is a buffer end;
   a node with 0 connections asserts. **A node of 3 or more connections without a pattern is a dead end, not "first listed".**
5. The result also gives whether the new ribbon is entered by the end it arrived by (so direction flips) and the position on it.
   The "end" of a connection is 1.0 for the far end of a ribbon and a sentinel (0xFFFFFFFF) for the start.

**Rule 7, follower flag** (follower slot 23, no arguments): 0 for `cTrackFollower`, `cRoadFollower`, `cLoftFollower`,
`cConsistFollower`; **1 for `cLogicalPassingTrackFollower`**. With 0 a follower entering a junction from a branch (the trailing direction) always goes on to the
toe, whatever the state (run-through, the state is not changed here). With 1 it only does if the points are set for it; otherwise
there is no next ribbon. Facing moves (entering at the toe) follow the state in both cases. The logical-passing follower is
for the dispatcher/path code, not for vehicles.

**Turnout** (`cTurnoutPattern`, source `cTurnoutPattern.cpp`). Connection 0 = toe (main line in), 1 = main line out,
2 = turn-out ribbon. State at +100: 0 = main, 1 = turnout. At +96 is a blade value in 0..1 (animated; a sentinel at rest).
- From connection 0: state 0 → connection 1; state 1 → connection 2.
- From connection 1: always connection 0 (flag 0); with flag 1 only if state is 0.
- From connection 2: always connection 0 (flag 0); with flag 1 only if state is 1.
- `setState(node, from ribbon, to ribbon)`: the new state is the *other* connection's index minus 1 (to connection 1 → 0, to connection 2 → 1).
  Only the toe may be one of the pair. If the state changed, the blade value becomes `1 - blade` (or a first value if at rest) and the "turnout changed" notification
  is sent with the new state. A pair of two branches is invalid (assert).
- Slot 8/9 variants test whether two connections are linked: true only if exactly one is the toe.

**Time to move over** (turnout and slip patterns, slot 27 adds `dt / seconds` to the blade value). `seconds` is the
`TransitionTime` of an `iTrackRulesBlueprint::sPatternEntityDesc` of the track rules (`Network::getPatternEntityDesc`,
0x180B4A550): `ManualJunctionEntity` or `AutomaticJunctionEntity`, presumably by the pattern's `Manual` (the test is a
virtual call, slot 15). `oxfo_padd` rules give 1 for both. The `TransitionTime` stored with the pattern in `Tracks.bin`
is 0 in every shipped route.

**Player's keys.** `Drive Mode.xml` binds G to `SwitchJunctionAhead` and Shift+G to `SwitchJunctionBehind`.
The walk starts at that end of the player's train and follows the points as they are set, with no distance limit.

* In free roam (scenario class 0) the first points found are thrown. In any other class only hand-worked (`Manual`) points
  count; the others are walked past.
* In any other class than free roam, points another driver holds are refused with the message
  `RS_TXT_JUNCTION_LOCKED_MSG_BY_TRAIN` and that driver's name.
* A pattern's state does not change while it is locked (`cTrackPattern::isLocked`: a consist is on it). Hand-worked
  turnouts and three-ways are never locked, even with a train on them.

| Function | Address | What is there |
|---|---|---|
| (screen's key handler) `kWin::cScreenDrive::vf3_o328`; the walk | 0x180D930D0; 0x180D8BC00 | class test, which points |
| `cScenarioManager` slot 59 | 0x180C9AE00 | refusal and message |
| `cTrackPattern::isLocked`; `cTurnoutPattern::isLocked`, `c3WayPattern::isLocked` | 0x180B49720; 0x180AF6400, 0x180AFA940 | |

**Three-way** (`c3WayPattern`): connections 0 = toe, 1, 2, 3 = the three exits. State 0, 1, 2 → exit 1, 2, 3 from the toe. Entering from exit n goes
on to the toe (flag 0) or only if the state is n-1 (flag 1).

**Node of a pattern.** A node's reference to its pattern has the pattern and `PatternNodeIndex`: the slot of the pattern's node array this node fills (the pattern's `setNode` stores the node there;
`getNodeIndex` finds a node's slot by searching the array). Every shipped route agrees with the layouts below: `cTurnoutPattern` has node 0 (3 connections); `c3WayPattern` node 0 (4); `cCrossingPattern` node 0 (4);
`cSingleSlipPattern` nodes 0, 1 (3 each) and 2 (4); `cDoubleSlipPattern` nodes 0 to 3 (3 each) and 4 (4).

**Crossing** (`cCrossingPattern`): 4 connections, state at +56 (`mainLine` 0, `crossing` 1; constructor 0). A vehicle (flag 0) goes from connection i to connection (i+2) mod 4, whatever the state.
With flag 1 it only does if the state is 1 for i = 1 or 3, and 0 for i = 0 or 2; otherwise there is no next ribbon.

**Single slip** (`cSingleSlipPattern`): three nodes (+96, +104, +112), state at +144: `slippingState` 0, `crossingLineState` 1, `mainLineState` 2 (constructor 0).
Nodes 0 and 1 (toe = connection 0, plus two): from the toe, state 0 goes to connection 2, state 1 or 2 to connection 1; from connection 1 or 2 a vehicle goes to the toe.
Node 2 (the crossing, 4 connections): connection i to (i+2) mod 4 for a vehicle; with flag 1 only for the states that use that pair (not decoded in full).

**Double slip** (`cDoubleSlipPattern`): five nodes (+96 to +128), state at +160: `slippingState1` 0, `slippingState2` 1, `mainLineState` 2, `crossingLineState` 3 (constructor 0).
Nodes 0 to 3 (toe plus two): from the toe, states 0 and 1 go to connection 2, states 2 and 3 to connection 1; from connection 1 or 2 a vehicle goes to the toe.
Node 4 (the crossing, 4 connections): connection i to (i+2) mod 4 for a vehicle.

**Fixed patterns** (`cFixedNetworkPattern`; a node has them in its second reference, `FixedPatternRef` + `FixedPatternNodeIndex`, at node +32 — this is the "second object" of rule 2):
`cTraverserPattern`, `cTurntablePattern`, `cRoadCornerPattern`, `cRoadTPattern`, `cRoadXPattern`. Their `getNextRibbon` is slot 6. Traverser (0x180B3AC60) and turntable (0x180B3F6D0) do not use the node's connection list: the pattern holds its own array of 24-byte (ribbon, end) entries, and for one of its two end nodes
the result is the entry picked by the current position (traverser: offset / step rounded, the second end node adds half the entry count; turntable: angle × count / 2π rounded, likewise); arriving by an entry's ribbon gives the pattern's own ribbon. Not decoded further: how the array is stored in the route file, how the position is set, and the road patterns. `GetNextRibbon` (0x180B318E0) asks the ordinary pattern first and the fixed pattern only if there is none.

**Node speed limit** (`cTrackNode`, slot 33): a hash map from (ribbon index, kind 0..5) to a float limit; kinds are not named. A node with
no map gives -1.0 for 2 connections (unset) and +FLT_MAX otherwise. Set by `sub_180B33D40`.

**State names** (enum tables, IDA): turnout `straightOnState` = 0, `turnOutState` = 1; three-way `straightOnState` = 0, `turnOutLeftState` = 1,
`turnOutRightState` = 2. Both pattern constructors (`cTurnoutPattern::cTurnoutPattern` 0x180AF3FE0, `c3WayPattern::c3WayPattern` 0x180AF7790) set the state at +100 to 0
and the blade at +96 to a sentinel, so a pattern with no saved state is 0 (main / straight on); the route file's `State` and a scenario save override it.
**Connection order** (IDA): a node is loaded by appending each `Connection` with `cNetworkNode::AttachRibbon` (0x180B26080, vtable slot 36), in file order, to the vector
at +8 (24 bytes each). So the file's order is the index the patterns use (toe first); `PatternNodeIndex` is only which node of a multi-node pattern this is.
The 3-way assert strings list its ribbons as main in, main out, turn-out left, turn-out right (connections 0..3).

**Scenario points**: a scenario's `InitialSave.bin` holds a state per junction, keyed by `Pos`, which is where the
junction's node is on the track (all 699 on the ECML route within 1 cm). 5 to 20 per scenario differ from the route's.

**Engine**: all of the above is implemented for flag 0. Fixed patterns (traverser, turntable, road corner/T/X) are not decoded, so the engine keeps the first other connection for them (assumption).

## Speed limits and curvature (script queries)
Evidence: static analysis in IDA (2026-12-21); nothing traced.

1. The limit at a place is the `DefaultSpeedLimit` of the track rules blueprint laid there, unless a speed
   limit stretch (`cTrackNetworkSpeedLimit`) covers it. Each has a primary value and a secondary one for
   slower trains. The driver's `ServiceClass` picks which: classes 4-7 (High-speed, Express, Standard and Low-speed
   freight) get the **secondary** value, every other class (and a vehicle with no driver) the **primary** one
   (`cDriver::vf25` 0x1808BFDE0 -> flag passed to `NetworkProperties::GetLineSpeedLimitLowest` 0x1811B9A80; the stretch
   holds primary at +0x3C and secondary at +0x40, the lowest value is returned). Values: see bin-scenario.md "Driver
   instruction targets".
2. Both are in the unit of the track rules (`SpeedUnitValue`) at that place: mph (x 0.44704 to m/s) or km/h (x 1/3.6).
   **The HUD and the distance to the next stop** have one unit (`cDriverInterface` +0x208), read from the rules under the driven train's front when the HUD is made
   (0x180DC0470): when the player gets a train to drive and when the HUD mode changes. It stays the same when the train crosses to other rules, and where there are none;
   it begins as mph (0x180DBD010). Watching for speeding reads the unit under the train every time (`cErrorMonitor::MonitorSpeed` 0x180C85A90).
2a. **The speed limit shown (HUD, `GetCurrentSpeedLimit`)** is the **lowest** limit (primary or secondary by rule 1) over the
   stretch of track under the whole train: `GetLineSpeedLimitLowest` takes the leading follower and the consist length
   (`cConsist::vf64` -> the physics consist's length) and returns the minimum. The same call is made by
   `cRailVehicle::Lua_GetCurrentSpeedLimit` 0x180C12D90 and the HUD container code 0x180EFF7D0.
3. `GetNextSpeedLimit` searches from the vehicle's **own** front follower forwards, or from its rear
   follower turned round backwards, starting `minDistance` further on, ribbon by ribbon as points are set.
4. What comes first counts:
   - the limit changes from the one at the start: type 1;
   - a speed sign whose own Z axis points the way the search goes, less than √100000 ≈ 316 m from its place on the track:
     type 2, with the track's limit there, even if that is no change;
   - link 0 of a signal that faces the follower, if the link the points lead on to has a speed of route: type 3 with that speed;
     then, at that link itself, type 3 with the largest number there is, which says that it ends;
   - the end of the track: type 0, limit 0.
   A sign or signal at the same distance as a change of limit wins. Nothing within range: type -1, and the distance given is
   `maxDistance`. A sign or signal must be at least 0.01 m past `minDistance`.
5. Curvature is that of the curve under the follower (0 on straights), negated when the follower runs
   against the ribbon: positive is to the right of the way it faces.

## Models along a section
Confirmed in IDA; seen in the engine on Hanwell viaduct (route `00000001…`), not compared with the running game.
Viaducts, bridge ends and fence posts are models placed along a ribbon, named in the section's
`cSectionRenderBlueprint`. Only the ribbon's own (`BlueprintID`) section has them, not the secondary or
electrification one. The outline is swept as well; for many viaducts it is empty or `invisible`.

1. Points are taken every `PopulationFrequency` metres from the start of the property, and one more at its end if
   none falls within 0.001 m of it. With 0 or less there are only the two ends.
2. `MiddleGeometryBPID` goes on every point but the first and last, `StartGeometryBPID` on the first, `EndGeometryBPID`
   on the last. Only the `GeometryID` of the blueprint's first render component is drawn, not its children.
3. X is the right of the direction of travel, Y is straight up, Z is ahead with the slope as its Y (a shear, not a turn).
   Slope = height difference / `PopulationFrequency`: points 0 to 1 for the start, 1 to 2 for all middle ones, and
   n-3 to n-2 for the end (n points; 0 with fewer than 3).
4. `RotateEndGeometry` turns the **start** model to face back. It is true when the blueprint leaves it out
   (constructor), as the Kuju ones do. The start's slope is negated either way.
5. The start model shows if the ribbon's start is at a node with one connection, and the end model likewise. An end
   without a node (common on older routes) shows none. Between two sections of a ribbon with different blueprints,
   each shows its model there if its own `CapIfSectionTypeChange` is true.
6. `LoftScaleFactor` multiplies the X of the swept outline only: not its height, the models or the wires.

## Wires in lofts (`cCurveCatenary`)

Seen from above a wire is a straight. What it does in height depends on the section blueprint's
`SpecialCurve` (enum: eWire 4, eCatenary 5, eCompoundCatenary 6). Heights are relative to the ribbon's
height at that distance, which is where the hanging (messenger) wire is held up.

- **eWire** (hanging wire; `ACat_wire_02`, return wires, pylon wires): at fraction t of the curve's length
  it is `A0.y + (A1.y − A0.y)·t + s·(cosh((2t − 1)/s) − cosh(1/s))` above the ribbon, with `s` = CurveScale
  and `A0`/`A1` = StartOffsetA / EndOffsetA. The dip does not depend on the span: at s = 0.75 it is 0.77 m
  in the middle, 0.54 m on average. Built at 0x1809D6340 (`LoftCatenary::BuildHangingWire`, 8 steps).
- **eCatenary** (contact wire; `ACat_wire_01`, `Wires\ohle_contact_wire`): drawn straight from
  StartOffsetB to EndOffsetB, which are x, y, z, w added to the ribbon point (on King's Lynn y is −0.16 to
  −1.74 and x, z are millimetres). Droppers are drawn every length/6 m (at least 4 steps, not at the ends)
  between the contact wire and a hanging wire computed as above from the A offsets; if that would come
  within 5 cm of the contact wire anywhere, its scale grows by a quarter of `s` and it is tried again
  (up to 8 times). The same builder draws that hanging wire (a second polyline through the
  flattened points), so a contact wire ribbon is all three: contact wire, hanging wire, droppers.
  There is no separate eWire ribbon over it. Built at 0x1809D6750.
- eCompoundCatenary: 0x1809D7190, not read yet.

## Banking

*Static (IDA, 2026-12-28).*

* Only a ribbon with `Superelevated` set is banked. The numbers are `DefaultSuperelevation`
  (`MaxCantAngleDegrees`, `CurveToAnglePercent`) of the track rules at the ribbon's start; none without them.
* At a point: `cant = clamp(CurveToAnglePercent · κ, −max, +max)`, `κ` the signed curvature (positive to the right),
  `max` in radians, `CurveToAnglePercent` used as it stands (50 on a 500 m curve: 0.1 rad). Positive cant lowers
  the right rail going up the ribbon, so the track leans into the bend.
* Drawn track: `cNetworkRibbon_ApplyCant` turns each sampled point's right vector about the line, so the whole
  cross-section turns. Only the primary and secondary sections ask for it. Electrification sections, wires,
  droppers and everything the junction builders draw (`a7 = 0` to `cNetworkRibbon::vf24`/`vf25`) stay upright.
* Vehicles: see [consist.md](consist.md) rules 8 and 9.

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| 1, 2, 4 | `Network::cNetworkFollower::Move` | 0x180B27A60 | Slot 19. |
| 3 | `Network::cNetworkFollower::AdvanceToNextRibbon` | 0x180B274A0 | Slot 36. |
| 5 | `Network::cNetworkFollower::EnumeratePropertiesAhead` | 0x180B286F0 | Slot 22. |
| 2 | `Network::cNetworkFollower::CheckForTriggers` | 0x180B29920 | Already named. |
| 3 | `cTrackNode::GetNextRibbon` | 0x180B318E0 | Node slot 17. |
| junction | `cTurnoutPattern::getNextRibbon` / `setState` | 0x180AF4400 / 0x180AF5D50 | Pattern slots 6 and 12. |
| junction | `c3WayPattern::getNextRibbon`, `cSingleSlipPattern::…`, `cDoubleSlipPattern::…`, `cCrossingPattern::…` | 0x180AF7C10, 0x180AD8940, 0x180ADDC70, 0x180AD4F50 | Pattern slot 6. |
| junction | pattern constructors | 0x180AF3FE0 (turnout), 0x180AF7790 (3-way), 0x180AD7E60 (single slip), 0x180ADD060 (double slip), 0x180AD4C00 (crossing) | Initial state 0. |
| junction | state names | enum tables at 0x18167B300 (3-way), 0x18167B380 (crossing), 0x18167B3E0 (double slip), 0x18167B470 (single slip), 0x18167B4D8 (turnout) | name pointer then value. |
| node | `cNetworkNode::AttachRibbon` | 0x180B26080 | Appends a connection, so file order is the index. |
| 7 | `cLogicalPassingTrackFollower::RespectsPointState` | 0x180B2A840 | Follower slot 23 (the others return 0 from 0x180AA1920). |
| 1 | slot 37 | 0x180B27830 | Empty hook (`nullsub`), called before and after a move. |
| limits | `cRailVehicle::Lua_GetNextSpeedLimit` | 0x180c12950 | arguments, start follower |
| limits | `cConsist::FindNextSpeedLimit` | 0x180c2bfd0 | the search; track rules limit at +120 / +124, unit at +192 |
| limits | `cConsist::FindNextSpeedLimit_Stretch` | 0x180c3e290 | speed limit stretches |
| limits | `cConsist::FindNextSpeedLimit_SignOrSignal` | 0x180c3e650 | signs and signal speeds |
| limits | `cConsist::FindNextRestrictiveSignal` | 0x180c2b270 | next `Stopping` signal at state 1 or 2: [signalling.md](signalling.md) |
| limits | `cRailVehicle::CloneFollower` | 0x180c0d7f0 | copy of a vehicle's follower for a search |
| curve | `cRailVehicle::Lua_GetCurvature` | 0x180c11830 | curvature and its sign |
| curve | `cRailVehicle::Lua_GetCurvatureAhead` | 0x180c11a50 | front or rear follower, moved |
| banking | `Network::cTrackRibbon::vf76`, `vf77`, `vf78`, `vf79` | 0x180A94740, 0x180AFCF70, 0x180AFD000, 0x180AFD040 | superelevated; cant at a distance; max; curve-to-angle |
| banking | `cNetworkRibbon_ApplyCant`, `cNetworkRibbon_SamplePoints` | 0x180B1B210, 0x180B1AD40 | drawn points |
| banking | `cNetworkBuilder::LoftRibbonSection` | 0x1809D5B90 | which sections ask for cant |
| models | `cNetworkBuilder::LoftRibbonSection` | 0x1809D5B90 | samples the points (list 0x1817B2A08) |
| models | `Network::cNetworkGeometry::vf9` | 0x180A11580 | loads the three models, start and end matrices |
| models | `cNetworkGeometry::BuildMiddleInstances`, `DrawMiddleModels` | 0x180A16750, 0x180A16310 | middle matrices |
| models | `cNetworkGeometry::Render`, `DrawStartModel` | 0x180A135C0, 0x180A15D50 | which ends show |
| models | `cSectionRenderBlueprint::ctor` | 0x180657320 | defaults |
| models | `cCurveStraight::getNumPointsFixed`, `tesselateFixed` | 0x180703110, 0x1807043C0 | spacing |
| width | `RSLofter::cLofter::doLoft` | 0x180A30260 | fourth argument scales X |

## Engine notes
- Rules 1-5 are in `tsc-engine` (`script/src/track.rs`, `viewer/src/route/ahead.rs`), reading the line every 10 m the train moves.
`world::TrackFollower::advance` implements rules 1, 3, 4 and 7 (flag 0) for turnouts, three-ways, slips and crossings (no triggers). Traversers, turntables and road patterns take the first other connection: an assumption until they are decoded (Q10).

## Open questions
- Traverser, turntable and road patterns: how the route file stores their entries and positions (G03 remainder). Slip and crossing flag 1 rules in full. How does `setState` pick the state for a slip?
- What is the +528 / +520 callback on the ribbon (probably "follower left" / "follower entered")?
- How do consists use followers (one per bogie or wheelset, or per vehicle)?
