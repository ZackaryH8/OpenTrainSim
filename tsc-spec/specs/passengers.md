# Passengers

Status: draft (read in IDA; how many, where and for how long compared with the running game at Oxford)
Related: [scenarios.md](scenarios.md) "Passengers" (the player's stop), [formats/bin-scenario.md](formats/bin-scenario.md) "The door key", [animation.md](animation.md)
Evidence: IDA, the installed blueprints and routes, and the memory of the running game (2026-12-30: "Oxford to Reading Local", detail 0)

## Purpose
People come onto the platforms, wait, walk to the doors of a train that loads and get in; others get out and leave. Each platform
is run by a `cPlatformController`, each person is a `cPlatformPassenger` (an OpenSteer `SimpleVehicle`). The people seated in the
carriages are something else: plain models that are children of the vehicle. Nobody moves from one to the other.

## Inputs
| Input | Units | Source |
|---|---|---|
| `PlatformCharacter` | blueprint | `cPlatformSectionBlueprint` of the loft: the list of characters. Without one the platform has no people |
| `EntrancePointSpacing`, `WaitingPointSpacing`, `ExitPointSpacing` | m along the loft | same |
| `EntrancePointOffset`, `WaitingPointOffset`, `ExitPointOffset` | m to the right of the loft's line | same |
| `LoadingTimeSeconds` | s, 0 for the default of 30 | same |
| `PlatformCharacters` | | `cPlatformCharactersBlueprint`: `PlatformCharacter`, `PercentageUsage`, `WalkGroundSpeed` and `ShuffleGroundSpeed` (m/s), `UseInSpring/Summer/Autumn/Winter`, `UseInDry`, `UseInRain` (absent in older files: all allowed) |
| `PopulationDensity` | % | same file, by time of day (`TimebandStart`); a loft's `cPlatformDescriptorProperty` replaces it. Files hold hours, minutes and seconds |
| `AudioControl` | | same file: the platform's sound (rule 27) |
| `EditorGroundOffset` | m | section: how high the platform is above the ground (rule 9) |
| `EdgeContainer` | m from the loft's start | descriptor: pairs of points, one on each side, that give the platform's outline |
| `cPlatformGateProperty` | | gates on the loft, by `GateDirection`: `eGateEntry` 0, `eGateExit` 1, `eGateBoth` 2, `eGateInterestPoint` 3 |
| `cPassengerDoorwayDef` | m | `CargoDef` of the vehicle: `DoorSide` (`LHS`, `RHS`), `OffsetX`, `OffsetZ`. `RatePerSecond` is kept but nothing uses it |
| `GameplayPassengerCharacters` | 0, 1 | option 12: nobody new appears while it is 0. A new profile has 1 |
| `DetailPassengerCharacters` | 0, 1, 2 | option 24: scales how many (rule 3). Set by the graphics preset: 0, 0, 1, 2, 2 from the lowest to the highest |

The stock lists have four characters at 25 % each, walking at 1.5 m/s (men) or 1 m/s (women), shuffling at 1 m/s, and a density of
20 % all day. Each has one clip `wait`, one `walk` and one `shuffle`.

## Behaviour

### How many
1. A platform is any loft ribbon whose section is a `cPlatformSectionBlueprint` with a character list. It has people only while its
   start is within 800 m (level distance) of the player's vehicle. Beyond that they are all removed at once.
2. Width `w` = the section's `CrossSectionWidth` (4 m if that is 0.1 or less) × the loft's scale.
3. Density `D` = percentage of the last time band that has begun, × 1, 0.5 or 0.2 for `DetailPassengerCharacters` 2, 1 or 0. It is
   read at once and then every 300 s.
4. Every 10 s, the first time at once, one person is added if `D/100 · length > number there`. So a platform fills one by one; it is
   never filled in advance. With 20 % that is one for every 5 m in the end (every 25 m at the lowest detail).
5. The character is drawn at random by `PercentageUsage` among those allowed in the season and the weather (rain: precipitation
   above 0). If none is allowed it is the first.

### Where they stand and how they get there
6. Points are placed every `spacing` along the loft, the first one `spacing` from its start: ⌊length / spacing⌋ of them, or one at
   the start when the spacing is 0.
7. A new person starts at a random entry gate (`eGateEntry`, `eGateBoth`) if there are any, else at a random entrance point.
8. The place to wait is a node of a grid laid over the platform: a row every 0.25 m along the loft, 19 columns 0.25 m apart across it
   (−2.25 to 2.25 m). Row: the mean of two random rows. Column: 5 + the mean of three random numbers 0 to 8. So people gather
   towards the middle.
9. A node is blocked if it is outside the outline (the descriptor's, else the loft at ± w/2 with a point every 10 m) or in an
   obstacle. Obstacles are the collision boxes (`cCollisionComponent`) of every scenery object with a model whose origin is between
   `EditorGroundOffset` below the platform and 2.5 m above it (the platform's height is that of its start, also where it slopes), and no further from the loft's line than half of (the box's larger
   side + `w`). Each is a level rectangle, square to the object: a turn of the box within its object is ignored.
   A `cCollisionVolumeComponent` counts as well, though it is not seen in play: a rectangle of its `Width` and `Length` round its origin,
   square to it, if its origin is less than half its `Height` above the platform. There is no limit below. The route saves the size
   (`Saved` 1); otherwise it is the blueprint's. Of the installed routes Liverpool–Manchester and the ATS King's Lynn one have them on
   51 platforms with people, 173 in all.
   **A place counts as inside a rectangle when the straight line from it to the object's origin crosses none of the sides.** That is only
   right if the origin is in the rectangle. If it is not, nearly every place counts, and two such boxes with the origin between them
   (a bench) block the whole platform: nobody waits, gets on or gets off there. Seen in the game: the two long platforms of Oxford
   have 0 of 18753 free nodes and nobody on them, the short one 2152 of 3876 and its 3 people.
10. The way there is an A* search over the four neighbours of each node, each step costing 5, with the corners that are not needed
    removed; path radius 0.4 m. It starts at the node nearest to the person, or the nearest free one. If
    there is no way, or the place itself is blocked, it goes along the loft to a random waiting point, a corner every 10 m,
    radius 1 m. If the start or the end of that is inside an obstacle there is no way at all, and the person does not appear.

### States
| State | What | Leaves it |
|---|---|---|
| 1 | walks to where it will wait | to 3 once the platform is loading; to 2 within 4 path radii of the end |
| 2 | waits, standing | to 3 once loading. Near the end of its idle clip (over 0.9 of it) it picks another at random; with chance 0.001 it goes to a new place instead (1): a point of interest within 25 m every other time, else a new random one |
| 3 | walks straight to the waiting point of the nearest door (a random side if both load) | to 4 within 3 m + a random 0 to 1 m. With no door it goes back to 2 |
| 4 | stands by the door | to 5 once everyone who gets off there is out |
| 5 | walks to the door itself | to 7 within 1.5 m |
| 6 | got off: walks to a random exit gate (`eGateExit`, `eGateBoth`), else exit point | to 7 within the path radius + 0 to 1 m of the end |
| 7 | fades out | to 8 when gone |
| 8 | is removed, one a frame | |

11. The nearest door is by distance from the person. Its waiting point is `w/2` out from the doorway, its door point 1 m out.
12. Nothing sends a person in 3, 4 or 5 back when loading ends: one still at the door waits there for the next train.
13. Fade in at the start and out at the end: 0.3 s each.

### Movement
14. Top speed = `WalkGroundSpeed` × (1 ± 0.1 at random). OpenSteer values: mass 1, radius 0.35 m, most force 25. They keep level with the loft.
15. States 2, 4: brake to a stand. State 5: seek the door. Others: follow the path, and walk on ahead when nothing else pulls and
    they are slower than their top speed.
16. Before that, in this order and only the first that asks for anything: keep off the platform's edges, keep off obstacles (both left out
    in state 5 and on a path from the grid), keep off the others on the platform. An edge or a rectangle counts when the place 3 s ahead at
    the present speed is beyond it (an edge only from the inside). The pull is 25 × the unit vector away from the rectangle's
    middle, sideways, or along the edge anticlockwise, + 0.75 × 25 forwards.

### Animation
17. Slower than 0.1 m/s: an idle clip, one of those whose name begins with `wait`. Faster than top speed − 0.1 m/s: `walk`. Between: `shuffle`.
18. A change of clip, also from one idle clip to another, is blended over 0.5 s. The models look along −Z, so they are placed turned round. A waiting person further than 100 m from the camera is not animated.

### Loading
19. A train starts it when its doors are opened at the platform (`cConsist::LoadCargo`). AI drivers call the same on reaching a stop, so
    **people board and leave AI trains too**.
20. Time: 30 s at the least. A target of a passenger stop that is `Timetabled` takes until 5 s before its `DueTime` if that is longer.
    Without one it is `LoadingTimeSeconds`, else 30 s: the player's door key and load key give no time of their own (seen in the
    game: between 18 and 33 s from the key to "Instruction complete"). AI drivers give the instruction's (scenarios.md, "Passengers"),
    or the time until 5 s before they leave. The 35 s there are otherwise only for telling when a train is due.
    It **only runs once everyone who gets off is out**, so a stop lasts that much longer (2 s with 12 people and 6 doors). At the
    end the doors are told to shut and the vehicles' cargo is no longer transferring, which ends the player's stop. Those getting on
    do not affect it: whoever is not in when it ends stays.
21. The platform is on the side of the train where its line lies. Only doorways on that side count.
22. ⌊doors · D / 10⌋ people get off (`D` after the detail setting). Each second one comes out of **every** door until that
    many are out, on the door point moved by −0.5 to 0.5 m along the train. Nobody gets on until all are out.
23. A train already loading there is not begun again, nor one beyond 800 m.

### Seated passengers
24. They are the vehicle's children whose name begins with `Passenger` (`Passengers1` to `Passengers3` on the Mk3 TSO), each a whole carriage's
    worth of people in one model. A vehicle starts with them shown.
25. When a passenger stop succeeds they are shown, or hidden if it has `UnloadPassengers`, over a 3 s fade. The `show_passengers`
    command does the same over 5 s. A driver with `UnloadedAtStart` starts with them hidden.
26. The two options do not touch them. `cPassengerSeatDef` in `CargoDef` is not used to draw anyone.

### Sound
27. Only one platform sounds: the nearest to the camera of those whose line comes within 300.2 m of it (level distance; which is
    nearest goes by the distance in space). If that one has no `AudioControl` nothing is heard, also when another further away has.
28. The sound is at the point of its line nearest to the camera and moves with it. It is made anew when another platform is the
    nearest. Group mask 7, no speed.
29. Its one controller is `NumberOfPeopleOnPlatform`: everyone there, in any state. The stock controls (`UK Platform`, `DE Platform`)
    have a crowd loop, silent up to 5 people and at full volume from 40, and coughs and sneezes now and then, however many there are.
    Both are heard only from outside a cab and within 50 m.

## Timing
Once for each simulation update, after the trains have moved.

## Edge cases
- A descriptor without time bands leaves the density at 0: such a platform stays empty.
- An option switched off during a drive lets those there stay and go on as they were.
- `-ShowPassengerState` draws bars over their heads that tell the state.

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| 1, 2 | `cPlatformController::SetUp` | 0x180D41D90 | section, list, width |
| 1, 4, 20 | `cPlatformController::Update` | 0x180D414F0 | the timers |
| 3 | `cPlatformController::RefreshPopulationDensity` | 0x180D4BC90 | bands, detail |
| 3 | `cGraphicsEngine::Get/SetPassengerCharacterDetail` | 0x1808D0DE0, 0x180907FF0 | +0x208; set from option 24 by `cOptions::vf13` |
| 5 | `cPlatformController::ChooseRandomCharacterBP` | 0x180D4B9E0 | |
| 7 | `cPlatformController::SpawnWaitingPassenger` | 0x180D4A9B0 | |
| 8 | `cPlatformController::RandomWaitingPlace`, `RandomWaitingColumn` | 0x180D46860, 0x180D53A40 | |
| 9 | `cPlatformController::BuildObstaclesAndGrid`, `BuildPathGrid` | 0x180D4A1D0, 0x180D4C9F0 | |
| 9 | `OpenSteer::RectangularObstacle::vf3` | 0x180D5C5B0 | the test for inside; the origin is at +56 |
| 20 | `cConsist::LoadCargo`; `cPickUpPassengers::vf41` | 0x180C206C0; 0x180889170 | the time; its least, 30 |
| 9 | visitor of the scenery; `cLoftSectionBlueprint::get_EditorGroundOffset` | 0x180D503A0; 0x1806CC280 | +0xB0, read through 0x180698640 |
| 9 | `cVolume::vf7_o832`, `cVolume::preSetup` | 0x180997D90, 0x180997F20 | size by axis (+0x350); the blueprint's unless `Saved` |
| 9 | `cNetworkRibbon_GetHeight` | 0x180B1A220 | asked for at 0; kept at controller +280 |
| 9 | `cPlatformController::BuildOutline`, `BuildEdgeObstacles` | 0x180D4D320, 0x180D4E370 | |
| 10 | `cPlatformController::FindGridPath`, `PathAlongRibbon` | 0x180D46A50, 0x180D47790 | |
| 6 | `cPlatformController::PlaceBesideRibbon` | 0x180D49FD0 | the offset is along the ribbon's X, its right |
| states | `cPlatformPassenger::checkForStateChangeNeeded`, `EnterState` | 0x180D5F7C0, 0x180D5F520 | state at +248 |
| 11 | `cPlatformPassenger::ChooseDoor`, `cPlatformController::NearestDoor` | 0x180D60810, 0x180D44090 | |
| 13 | `cPlatformPassenger::UpdateFade` | 0x180D5F240 | |
| 14 | `cPlatformPassenger::ctor` | 0x180D5DE30 | |
| 15, 16 | `cPlatformPassenger::Steer` | 0x180D60170 | |
| 16 | `OpenSteer::RectangularObstacle::steerToAvoid`, `IsCrossedBy` | 0x180D5C360, 0x180D5C610 | |
| 16 | `OpenSteer::EdgeObstacle::steerToAvoid` | 0x180D5CB10 | |
| 17, 18 | `cPlatformPassenger::Update` | 0x180D5ED80 | |
| 19 | `cConsist::LoadCargo`, `cDriver::OnDestinationReached` | 0x180C206C0, 0x1808B17A0 | |
| 20–22 | `cPlatformController::StartLoading`, `SpawnAlightingPassenger` | 0x180D42A00, 0x180D4AF20 | |
| 20 | `cPickUpPassengers::RuntimeUpdate` | 0x1808C81B0 | state 4 waits for the vehicles' transfers |
| 27 | `cPlatformManager::UpdateSound`; `cPlatformAudioManager::vf9` | 0x180D59880; 0x180D239B0 | nearest platform; the 300 m. `vf8`: one at a time |
| 27, 28 | `cPlatformAudioManager::vf6`, `vf7` | 0x180D233E0, 0x180D235B0 | choose it; place it and set the controller |
| 28 | `cPlatformController::StartSound`, `StopSound` | 0x180D44CF0, 0x180D44DF0 | proxy at +680, name at +752 |
| 29 | `cPlatformController::PeopleCount` | 0x180D44F00 | +184 |
| options | `cPlayerProfile::vf50`; `cOptions::vf10` | 0x18089BBE0; 0x1805E61D0 | defaults; presets in the table at 0x181215410 |
| 24, 25 | `cRailVehicle::ShowPassengers`, `UpdatePassengerFade` | 0x180C0BA20, 0x180C13630 | state +0x1C4, alpha +0x1C8, seconds +0x1CC |
| 25 | `cPickUpPassengers::vf14`, `cConsist::vf146` | 0x1808C9900, 0x180C2E3D0 | |

## Open questions
- Not compared with the running game: how people walk, board and get off (nobody did in that run), and AI trains.
