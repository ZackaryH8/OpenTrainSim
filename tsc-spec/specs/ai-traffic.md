# AI trains

Status: draft
Related Lua API: none
Evidence: static analysis in IDA (2026-12-27). In the engine, 2253 of the 2500 AI trains of the installed scenarios make all their
calls within 90 minutes, 217 are still on the way or yet to start, 30 are stuck.

## Purpose
How the scenario's trains without the player run: where they stop, how fast they go, when they leave, and who waits for whom.
Finding the way and setting the points is in [dispatcher.md](dispatcher.md), the instructions in [scenarios.md](scenarios.md).

## Behaviour

### In short
1. **AI trains are not simulated.** The dispatcher works out for each train a timetable of its whole way: when it comes to each
   point and how fast. The path follower then puts the train where that says it is now, and gives all its vehicles that speed.
   Forces, brakes, couplers and signals' aspects play no part. The player's train has a follower too, which only sets points.
2. While driven, its head lights are lit at the end that goes first, and its tail lights at the other
   (which state, and how scripts mix in: [lights.md](lights.md), rule 2).

### Where it goes
3. The way leads through the driver's targets in order, then to the final destination if that is not where the last target is.
4. A `Waypoint` target only steers the way: its place is handed over together with the next target that is not one. The train does
   not stop there, and nothing is timed there.
5. A target's place is both ends of its marker, each with its direction. In a portal, that is where the train leaves the route.
   An end's direction points out of the marker, and the way arrives at an end only going that way. So a train's **front stops
   at the far end** of a track marker, whichever side it comes from. (A stopping point has its own direction. A transfer
   point's place is moved along for the vehicle to be served.)
6. The speed to arrive with is the target's `MinSpeed` (mph; 0 is a stop). Passenger, freight and coupling jobs are stops. A portal
   is entered at 17.9 m/s. The final destination takes over the last target's `MinSpeed`.

### When it goes
7. It sets off at `StartTime`, taken from the scenario's start; a time before that is the next day's. It then has `StartSpeed`. When
   its way is found again later, it goes on with the speed it has.
8. At a stop it leaves at the later of `EarliestDepartureTime` (seconds after the scenario's start) and its arrival plus the time
   the stop takes (scenarios.md). This does not hold at a portal.
9. A train without a way tries again every 30 s.

### What a train can do
With m the mass of the train with its load, in tonnes:

10. Acceleration = Σ `MaxForce` × 4.44822 / (2 m), `MaxForce` in thousands of pounds-force.
11. Deceleration = Σ brake force / (1.5 m), in kN. An engine's brake force is `MaxForcePercentOfVehicleWeight` / 100 × its mass;
    other vehicles have it from their brake assembly.
12. Top speed = the highest `MaxSpeed` of its engines. If the engines' power P is known, it is lowered to the speed v at which
    (½ · 1.22 · A · `DragCoefficient` · v² + Σ `RollingFrictionCoefficient` · 9.8 · 1000 · mass) · v = P,
    with A = 1.2 × `CollisionHeight` × `CollisionWidth` of the first vehicle. It is found by halving, to 0.07 m/s.

### How fast it goes
13. On each ribbon: the lower of its lowest primary limit and the top speed, times the target's `Performance` / 100. The limit counts as
    mph here, whatever the route's unit.
14. A signal's speed for the way taken lowers it too, in the unit of the track rules, not scaled by `Performance`. For each
    signal trains stop at that faces the train, the first of its further links (index 1 up) that the way passes is taken. If its
    `SpeedLimit` is above 0, it holds from the signal to that link. A later signal whose link has one replaces it.
15. Between these it speeds up with (10), and brakes with (11) so that it is down to each lower speed where that begins.

### Who goes first
16. The way is cut into regions, from one signal that faces the train to the next. A region is one train's at a time.
17. A train must have a region from the moment it would have to brake for it (its speed / its deceleration before it gets there), so
    a train that gets its regions in time never slows for one. Otherwise it is given the earliest time the region is free for long enough, and waits
    before it, or before an earlier region if it would be in the way there.
18. Whole timetables are made ahead like this, so trains do not come to face each other on a single line.
19. If two trains want a region at once, the higher number goes first. With equal numbers, the one that has it keeps it. What a train has
    already been let into is never taken away.

| `ServiceClass` | Number | `ServiceClass` | Number |
|---|---|---|---|
| 0 special | 10 | 6 standard freight | 5 |
| 1 light engine | 1 | 7 low speed freight | 4 |
| 2 express passenger | 9 | 8 other freight | 3 |
| 3 stopping passenger | 8 | 9 empty stock | 100 |
| 4 high speed freight | 7 | 10 international | 12 |
| 5 express freight | 6 | | |

### At the end
20. Arriving at a stop, the target goes through its states from arrived to done at once, and its cargo is loaded with it. The train still stands for (8).
21. A train that gets to a portal as its destination is taken off the map.
    One whose final destination has a speed to arrive with (6) is not braked for it: it gets there at that speed, its way
    is complete, and it is moved no further.

### What its engines show
22. An engine that the player does not sit in gets three kinds of control every frame, for its sounds and gauges. With v its speed in m/s,
    a its acceleration, n the number of vehicles of the train, and m its mass plus the trailing mass per engine (tonnes):
    F = `MaxForce` · v / `MaxSpeed` · (n / 2 + 1) + a · m, no more than `MaxForce`; braking (a < 0) it is 0. The units are mixed like that.
    - `TractiveEffort` = F, negative going backwards.
    - `Current` = F / (4.44822 · `MaxForce`) · `MaxCurrent`, diesels and electrics.
    - `RPM`, `RPM2`, … for each `PowerUnit` moves towards `IdleRpm` + F / `MaxForce` · (`MaxRpm` − `IdleRpm`) by at most
      `MaxRpmChangePerSecond` · dt, twice a frame. A diesel-electric unit slower than its `ActivationSpeed` (mph) goes to 0 instead.

### Out of a portal
23. A train whose consist names a portal (`InPortalName`) is not on the map at the start. Its way is looked for from the points of that portal.
    Without a way it never appears.
24. On that way an exit node lies its own length from the portal. It goes there like any train, unseen. When it reaches the node, it is put
    on the track with its front there and its vehicles behind it, so its rear is at the portal, and `InPortalName` is cleared. From then on it
    is like any other train.

## Timing
Followers move every frame. Ways and timetables are made in steps spread over frames.

## Edge cases
- Picking up: the path request lists every consist that holds one of the target's listed vehicles, the player's too, except the train's own.
  Occupation by those consists is not counted, so the train is given the track they stand on. Contact is then as for any trains (consist.md 15).
- No installed scenario starts a train in a portal (`InPortalName` is empty in all 2669 AI trains).
- One AI coupling job is installed (a drop-off, GN scenario `51c897da`); what they do: consist.md rules 23a to 23c.

## IDA references

| Rule | Function | Address |
|---|---|---|
| 1 | `cPathFollower::Update`, `moveConsist`, `SetConsistVelocity` | 0x18087C3C0, 0x18087F760, 0x180880800 |
| 2 | `cConsist::SetLightState`, called from `cPathFollower::Update` | 0x180C39FF0, 0x18087D801 |
| 3, 7 | `cDriver::CreatePathRequest` | 0x1808B48D0 |
| 4 | `cDriver::CreatePathRequest::cTargetEnumerator::VisitTarget` | 0x1808BBEB0 |
| 5 | `cDriverInstructionTarget::AddDestinationsToList`, its `PropertyVisitor::Visit` | 0x1808A2040, 0x1808A5FB0 |
| 5 | track marker ends and their directions; position and direction along a range; the destination test (direction 1 = increasing position) | 0x1808A4010, 0x180DA4EB0, 0x181193F80 |
| 21 | `cPathFollower::Update` (end of the way), `cDriver::OnPathsComplete`, `cDriver::vf58` | 0x18087C3C0, 0x1808B23D0, 0x1808B2410 |
| 6 | `FillDriverState` of `cStopAtDestinations`, `cPickUpPassengers`, `cPickUpFuelOrFreight`, `cConsistOperations` | 0x1808CCDE0, 0x1808C9670, 0x1808C7930, 0x1808C1C10 |
| 8 | `cPathOccupationScheduler::EnumeratePath` (the departure at 0x18119D8C4) | 0x18119D7B0 |
| 9 | `cDriver::UpdatePathing` | 0x1808B5E80 |
| 10 to 12 | `cConsist::CalculatePerformance` | 0x180C394B0 |
| 10 to 12 | `cSimLiteVehicle::GetMaxForce`, `GetMaxBrakeForce`, `GetMaxSpeed` | 0x180C4B380, 0x180C51AE0, 0x180C4B390 |
| 13 | `cPathFinder::CanUseRibbon` | 0x1811950F0 |
| 14 | `cPathPropertyBuilder::ApplySignalSpeeds` (and occupation extensions), `ConvertSpeedLimit`; `cSignalProperty::GetLinkSpeedLimit` | 0x181199950, 0x18119C280; 0x180AEC420 |
| 15 | `cPathOccupationScheduler::EnumerateForward`, `EnumerateBackward`; `mathsUtility::SpeedAndDurationAtDistance` | 0x18119E240, 0x18119F350; 0x181105970 |
| 16 | `IsRegionStart`, `IsRegionEnd`, `CreateOccupationStackEntry`, `OnRegionExit` | 0x18119F8F0, 0x18119FA40, 0x18119FD80, 0x1811A0010 |
| 17 | `SetupPathAtFallbackNode`; the search for a free time | 0x18119DC70; 0x1811AE150 |
| 19 | `cOccupancyEnumerator::ResolveClash`, `CanTakeOver`; `cDriver::GetPriority` (table 0x18125FEB8) | 0x1811AE910, 0x1811AEA40; 0x1808AE0E0 |
| 21 | `cDriver::OnDestinationReached` | 0x1808B17A0 |
| 22 | `cSimLiteEngine::vf0`, `cSimLiteEngineDiesel::vf0`, `vf14`, `cSimLiteEngineDieselElectric::vf14`, `cSimLiteEngineElectric::vf0` | 0x180C4B130, 0x180C4D920, 0x180C4D9A0, 0x180C4DE80, 0x180C568C0 |
| 22 | `cSimLiteVehicle::SetControl`, `cSimLiteEngine::IsPlayerDriven` | 0x180C51B40, 0x180C4B030 |
| 23 | `cDriver::enumeratePortalForStartLocations`; `cConsist::getPortalByName`; `cConsistManager::AddPortalConsist` | 0x1808B0B80; 0x180C38D20; 0x180BBCC80 |
| 24 | `cPathPropertyBuilder::InsertNodeAtOffset`, `cPathFollower::EnterNode`, `cConsist::PlaceOnTrack` | 0x18119BF30, 0x180880DD0, 0x180C1D290 |
| Edge cases | the `cTargetEnumerator::VisitTarget` list; `cOccupancyEnumerator` constructor in `CreateOccupationStackEntry`, its `vf1` | 0x1808BBEB0; 0x18119FD80, 0x1811ADF10 |

## Open questions
- How far a transfer point's place is moved for a train (`cDriverInstructionTarget::AddDestinationsToList::PropertyVisitor::Visit`, 0x1808A5FB0): read in outline only.
- Rescheduling: when a timetable that no longer holds, for example because of the player, is made again, and how much of it.
- What the player's train keeps the others off (engine Q119).
- How fast a train may go while it is still in its portal (engine Q122).
- Whether anything slows a train for the stock it is to pick up (engine Q123).
