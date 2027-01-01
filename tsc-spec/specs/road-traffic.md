# Road traffic

Status: draft
Related Lua API: none
Evidence: read in IDA (static). The same code runs cars, ships and aircraft.

## Purpose
Cars that drive along roads, keep their distance, change lanes and stop at level crossings. For show only: nothing else looks at them.

## Inputs
| Input | Units | Source |
|---|---|---|
| `TrafficManagerBpID` | | road section blueprint: which controller its ribbons belong to |
| `cTrafficControllerBlueprint` | below | lanes, vehicles, density |
| `cVehiclePropBlueprint` | m, lane speed unit | each kind of vehicle |
| Game hour | h | time of day |
| Stop points | m along a ribbon, direction | level crossings |

## Behaviour

### Controllers
1. There is one controller for each different `TrafficManagerBpID`. Every ribbon (road piece) that names it becomes one of its tracks.
2. Limits on reading: release intervals at least 1 s; a lane's `fMaxSpeed` at least 1; a vehicle's `fTopSpeed` at least 10, length at least 0.5 m,
   `iLaneChangeProb` 1…100, `iPopulationDensity` at least 1. Each kind's share is its density over the sum, in percent.
3. Speeds are in km/h or mph by `_eSpeedType` (× 0.27778 or 0.44704).
4. Release interval by the hour: 7–9 and 16–18 `Heavy`, 10–15 `Light`, 19–6 `VeryLight`, and never under 3 s. It is chosen again when the hour changes.
5. At most `max(1, _iDensity · ⌊total length of its ribbons⌋ / 1000)` vehicles for a road, `_iDensity` for ships and aircraft. So density is vehicles per km.

### Bringing vehicles in
6. The first time a track is updated it is filled: spacing `max(1000 / _iDensity, 50, speed of lane 0 in m/s × release interval)`;
   `n = ⌊length / spacing⌋`, limited to what rule 5 leaves; then `n / 2` pairs, one each way, evenly spaced from each end.
7. After that, each time the release interval has gone by (the clock then restarts at a random 0 to ¼ of the interval), every track with an **open end**
   (no neighbour there in the same controller) lets in one vehicle at it, if rule 5 leaves room for it; the far end only if there is room for two.
   None are let in while 20 or more of the controller's vehicles stand still.
8. A vehicle: kind by the shares of rule 2, lane 0, top speed `min(lane, kind) − (0…19)`, at least 10, in the speed unit. A palettised kind gets three random values 0…254.
   Acceleration and braking are the same: road 7.5 m/s² from standing, aircraft 15 m/s² from top speed, ships 1.5 m/s² from half of it.
9. At the end of a track it goes on to the next one in the same controller, or is removed.

### Driving, each frame
`v` speed, `a` rule 8, `b = v²/(2a) + v + 1` (stopping distance and a second's gap), `L` the length.
10. Stop point ahead in its own direction within `b + L/2`, over following tracks too: brake by `a·dt`, down to 0.
11. Otherwise the next vehicle ahead in the same lane, or moving into it, within `b + L/2 + 10`. Too close is nearer in a straight line than
    `g = b + L/2 + L_other/2`, while not slower than it, or with `v` (as a distance) more than the gap. If too close:
    - with a higher top speed than the other, over 1 s since the last lane change was tried, and lane + 1 free (rule 12): move out;
    - otherwise brake by `a·dt`.
12. A lane is free when it exists, no stop point is within `b + L + 100`, nobody in it ahead is within `b`, and nobody in it behind is within
    that vehicle's own `b` (looking back (lane speed)²/15 m).
13. Otherwise speed up by `a·dt` to the top speed.
14. In any lane but the first, more than 1 s after the last try and not braking: go back one lane if it is free. Braking for a stop point puts the clock 10 s back.
15. Moving between lanes takes 2 s. Then the top speed is drawn again as in rule 8 for the new lane, but is never lower than before.

### Placing and drawing
16. Across the road: `(number of lanes − lane) · _fLaneWidth` from the ribbon's line to the vehicle's side for its direction; `_eLaneDirection` left-hand or right-hand drive picks
    the side. Up: `_fElevation`. Between lanes it is in proportion.
17. While moving over it is turned towards the new lane: `π/4 · x` with `x` the part done below ¼, `π/16` from ¼ to ¾, `π/4 · (1 − x)` above.
18. Road vehicles are drawn up to 800 m away.
19. Sound: `AudioControl` of the vehicle, at most `MaxSounds` at once on a track, a new one `Delay` + a part of `DelayVariation` seconds after the last.

### Level crossings
20. A closed crossing puts a stop point on the road's ribbon for each direction, and takes them off when it opens. Vehicles past it drive on.

## Timing
Once a frame, with a step of the scheduler's. Tracks of a controller one after the other, vehicles of a track in order along it.

## IDA references
| Rule | Function | Address |
|---|---|---|
| 1, 20 | `cTrafficManager::AddRibbon`, `::AddStopPoint`, `::RemoveStopPoint` | 0x180D57050, 0x180D57520, 0x180D575D0 |
| 2 | `cTrafficController::ReadBlueprint` | 0x180D64CC0 |
| 4 | `cTrafficController::ChooseReleaseInterval` | 0x180D66530 |
| 5 | `cTrafficController::MaximumVehicles` | 0x180D66870 |
| 7 | `cTrafficController::Update`, `cTrack::ReleaseVehicles` | 0x180D64980, 0x180D545A0 |
| 6 | `cTrack::FillWithVehicles` | 0x180D54630 |
| 8 | `cVehicle::ctor` | 0x180D62290 |
| 9, 13–15 | `cVehicle::Update` | 0x180D62A80 |
| 10 | `cTrack::MustVehicleStop`, `::HasStopPointAhead` | 0x180D54B10, 0x180D54BC0 |
| 11 | `cVehicle::SlowForTrafficAhead`, `cTrack::NextVehicleAhead` | 0x180D637D0, 0x180D54F60 |
| 12 | `cVehicle::CanChangeToLane`, `cTrack::NextVehicleBehind` | 0x180D63A60, 0x180D55200 |
| 16, 17 | `cVehicle::UpdateTransform` | 0x180D63E30 |
| 18 | `cVehicle::Draw` | 0x180D630E0 |
| 19 | `cTrack::UpdateSounds`, `cVehicle::UpdateSound` | 0x180D54D20, 0x180D63410 |

## Open questions
- Where on the ribbon a level crossing puts its stop points (`SetRoadOpen_Visit` 0x180B062D0).
- The sign of the sideways offset for each `_eLaneDirection`: check against a picture of a road.
- `iLaneChangeProb` is read but no use of it was seen. Headlights of vehicles were not looked at.
