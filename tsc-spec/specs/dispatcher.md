# Route setting and dispatcher

Status: draft (what AI trains do with their way: [ai-traffic.md](ai-traffic.md))
Related Lua API: none
Evidence: static analysis in IDA (2026-12-26). In the engine, 131 of the 131 installed scenarios with stops reach them all.

## Purpose
The game finds a way along the track from each train through all of its driver's targets, and sets the points for it.

## Which dispatcher
The running game uses `DispatcherV1` (saved games say so in their header). `Dispatcher\DispatcherV0` is not used.

## Setting the points

1. Each driver's way goes from the train through the targets of all instructions in order.
2. **Every train, the player's and the computer's**: from 1 s after points were last forced, every junction along the whole way
   is set to lead along it, if this train is the next to use it (rule 2a). A junction the way crosses twice is set for the
   first time only. A junction already set right is not touched. **Junctions worked by hand (`Manual`) are left alone** for the
   player's train, and set for the others.
   * 2a. **Who is next**: each junction has a list of bookings in order of time, made when the ways are. Those that ended before now
     are passed over. The first left decides: if it is another train's, the points are not set for this one, however far off
     that train still is. So a starting signal whose road crosses the path of an earlier train is at danger long before that
     train is in sight.
   * 2b. **Bookings** are made for the whole timetable at once, from signal to signal: from when the train would have to brake for the
     signal before the stretch until it has left it. The player's train is taken to go now, or at its `EarliestDepartureTime`.
   * 2c. **Clashes**: a later request takes a booking over only with a strictly higher priority (by `ServiceClass`), and never one of a train
     already let in. Else it looks for the next free time.
3. The way is found again every second from where the train is (AI trains: every 30 s). So points the player throws elsewhere
   on the way are set back within a second, unless they are worked by hand.
4. **Off the way.** If no way can be found from where the train is, it is tried again every second. If the current target has
   `HandleOffPath` and has not been arrived at, no new way is made from elsewhere: the player is warned, "Player train has left
   path Game Over in N Seconds", and after 60 s the drive ends (reason 7). It is called off when a way is found again. The
   warning is not given in free roam. Without `HandleOffPath` the new way simply starts from where the train is.
5. **Free roam**: there is no way to set. Once a second, going 5000 m from both ends of the player's train, every junction met
   from behind that no other train has reserved is set to lead from where the walk comes. Points met from the front are
   followed as they are set.
6. **Route map**: in free roam every junction can be clicked, otherwise only those worked by hand.

## Finding the way

7. Best first: the way with the least cost so far plus the least it can still cost. The cost is length × weight of each ribbon,
   plus 1000 for each time the train turns round.
8. Weight, with v the lowest primary limit on the ribbon (or the track rule's own where none covers it), as the route stores it:
   * freight: 0.99 + 0.02 · clamp(v − 20, 0, 200)/80;
   * others: 0.9 + 0.2 · 40/clamp(v + 20, 0, 200);
   * both kept between 0.9 and 1.1.
9. The least it can still cost is 1.1 × the known distance to the target, or 2.5 × the straight line where that is not known.
10. **Which lines are open**, by `ServiceClass`: 2, 3 and 10 are passenger trains, 4 to 9 freight, 0 and 1 may go anywhere. A
    `LineType` of main line or yard is open to all, a passenger line not to freight, a freight line not to passengers. An
    electric train needs electrification. Where a property does not cover the ribbon (within 0.5 m), the track rule's
    default counts.
11. A ribbon's `ExplicitDirection` is always obeyed.
12. **Turning round** is possible at a stop; elsewhere only with `ReversingAllowed` on the target, behind points, once the train and
    30 m more are past them. A standing train may start from either of its ends.

## States of a driver
0 none, 1 asked for, 2 failed, 3 failed in part, 4 found, 5 no longer valid, 6 to 9 fixed and stopping ways, 10 and 11
rescheduling, 12 to 14 temporary, 15 at the destination, 16 all done, 17 derailed, 18 off the way.

## IDA references

| Rule | Function | Address |
|---|---|---|
| | `DispatcherV1` dispatcher, `cDriver`, `cPathFollower` vtables | 0x1813E3008, 0x1812602A8, 0x18125A5A0 |
| 1, 3 | `cDriver::UpdatePathing`, `CreatePathRequest` | 0x1808B5E80, 0x1808B48D0 |
| 2 | `cPathFollower::UpdateJunctions`, `SetJunctionStatesToPath`, `ForceJunctionStates` | 0x18087D8C0, 0x18087E370, 0x18087DA00 |
| 2a | the visitor of a junction's bookings in `SetJunctionStatesToPath` | 0x180881750 |
| 2b | `EnumeratePath` | 0x18119D7B0 |
| 2c | `cOccupancyEnumerator::CanTakeOver`, `ResolveClash`, search for a free time, `cDriver::GetPriority` | 0x1811AEA40, 0x1811AE910, 0x1811AE150, 0x1808AE0E0 |
| 4 | `cDriver::UpdateOffPathTimer`, `ShowOffPathMessage`, `IsOffPathTooLong` | 0x1808AC980, 0x1808B64D0, 0x1808BFDD0 |
| 5 | `cDriver::SetTrailingJunctions` | 0x1808B67F0 |
| 7 | `cPathFinder::Step`, `GetCost`, `GetNextNode` | 0x181190F40, 0x181190830, 0x181194B80 |
| 8 | `GetSpeedLimitWeighting` | 0x181185BA0 |
| 9 | `cPathFinder::GetHeuristic` | 0x1811901F0 |
| 10, 11 | `cPathFinder::GetPermissionClass`, `CanUseRibbon`; `BuildRibbonPermission` | 0x181192080, 0x1811950F0; 0x18118B960 |
| 12 | `cPathFinder::TryReversing` | 0x181195340 |

## Open questions
- Rescheduling (G08, ai-traffic.md).
