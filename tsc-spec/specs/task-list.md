# Task list and action buttons (F1 while driving)

Status: draft (static; not checked against the running game)
Related Lua API: none
Evidence: IDA, the stock `Drive Mode.xml`, `Dialogs/TaskList.dlg`, `TaskListItem.dlg`, `ContextualIcons.dlg`, `en.lan`. No trace.

## Purpose
F1 opens two windows over the drive: at the top left the scenario's name, briefing and tasks (the stopping pattern with
its times), at the top right buttons for what can be done now. The drive goes on under them.

## Inputs
| Input | Units | Range | Source |
|---|---|---|---|
| Key | | F1 pressed, no Shift | `Drive Mode.xml`, event `DialogAssignment` |
| Name, briefing | text | | scenario properties; the briefing in the player's language, else English |
| Targets | | | the driver's active instructions (formats/bin-scenario.md) |
| Target state | enum | 2 arrived, 3 stopped, 4 loading, 5 succeeded, 6 failed | `cDriverInstructionTarget::getState` |

The event is named after `Dialogs/DialogAssignment.dlg` (tabs Description, Assignments, Controls). That dialog is still
loaded, but the key does not open it.

## Behaviour

### Opening
1. The key and the Close button (id 103) show or hide both windows together. When shown, the keyboard goes to the list if it
   has rows, else to the buttons if one is enabled.
2. The map and the pause windows hide them and bring them back when closed.

### Left window
3. `TaskList.dlg` is 320 × 546 px. From the top: the name (font 4, dots if too long), "Briefing" (font 14), the briefing
   (font 2, wrapped to 288), a line, "Task List" (font 14), the list. The briefing is as high as its text; all below
   moves with it, and the list gets what is left of 413 px.
4. Every target that is neither `Waypoint` nor `Hidden` has a numbered row, with these differences from the map's list
   (route-map.md): several targets of one `PickUpFuelOrFreight` at the same entity with the same `PickingUp` are one row
   that says " (xN) ", N counting all of them. It is ticked once none is left.
5. A row is 256 px wide and as high as its text + 5, at least 44: number (font 6), sentence (184 px wide), and a tick or
   cross (19 × 19, alpha 60/128) once it succeeded or failed.
6. The sentence has the map's words in white, font 4, with the place in (.9, .71, 0). Once over it is all grey .25 in font 3
   and the number is grey .4.
7. A `Timetabled` target ends with "Arr HH:MM Dep HH:MM". Departure is scenario start + `DueTime`, arrival is `Duration`
   earlier, both mod 86 400 s. Formats: `RS_TXT_WINDOWSMANAGER_DIALOGASSIGNMENTDETAILS_ARRIVALTIMES`, `…_DEPARTURETIMES`.
8. The current target's row is selected. The list is made again when the driver or the current target changes.
9. Selecting a row (a click, or the list selecting it itself): with the map open, the map goes there. Else the sign in
   the world (rules 18 to 23) marks that target in place of the current one until it succeeds or fails.
   Each time the list is made again (rule 8, and so on opening) it selects the current target, which puts the sign back on it.

### Buttons
10. 80 × 80 px each in a column with room for 6, pictures from `2013_ui_HUD_Action_Icons` (cells of 80 px, 85 px apart,
    from 3 px). A disabled one has half the alpha. Words are `RS_TXT_CTXT_*`.

| No. | Words | Cell (column, row) | Does |
|---|---|---|---|
| 0 | `NONE` | 0, 0 | nothing |
| 1 | `LOAD_PASSENGERS` | 2, 0 | loads |
| 2 | `LOAD_FREIGHT` | 3, 0 | loads |
| 3 | `UNLOAD_FREIGHT` | 4, 0 | unloads |
| 4, 5 | `REQUEST_SPAD_AHEAD`, `_BEHIND` | 5, 0; 0, 1 | asks to pass the signal at danger |
| 6 | `COUPLE_WAGONS` | 1, 1 | manual couple |
| 7 | `UNCOUPLE_WAGONS` | 2, 1 | uncouples |
| 8, 9 | `SWITCH_JUNCTION_AHEAD`, `_BEHIND` | 3, 1; 4, 1 | switches the points |
| 10 | `CYCLE_CABS` | 3, 3 | goes to the next cab |
| 11 | `STOP_AT_DESTINATION` ("Wait") | 1, 3 | nothing |
| 12 | `LOAD_FUEL` | 1, 2 | loads |

11. First comes the current target's job, while its state is 2 to 4:
    - passengers: 1, enabled in state 3;
    - a stop that is no waypoint and has `MinSpeed` 0: 11, never enabled;
    - freight: 2 or 3, or 12 for coal, diesel and water; enabled in state 3;
    - `AddToFront`, `AddToBack`: 6, enabled with a vehicle to couple to. `Marshall`: 7, enabled in state 2.
      `DropOffRailVehicle`: 7, enabled.
    - A coupling job goes on while the train moves, so its state changes without a stop: 3 is not used, 2 is "reached" (rule 16).
12. **Free roam** (`GetScenarioClass` 0; from 0x180F3F435) then adds, also after a button of rule 11, all enabled:
    - to load or unload, with the first vehicle at a transfer point that has something to do for it (`cConsist::vf82` 0x180C20F90). The direction is neither the
      job's nor the point's (`cTransferPointComponent::vf5` 0x180AC96F0): a **full** hold is unloaded, any other loaded, and only if the point can do that
      (`CanServeCargo` 0x180ACA850) and the vehicle stands (v² < 0.01). Unloading is 3; loading is 12 if the cargo at the **current target's** place is coal, diesel or
      water, else 2. Without such a point, a passenger vehicle at a platform (property type 19, taken to be one) gives 1;
    - to couple: 6, if there is a vehicle to couple to at either end.
    The buttons carry the direction themselves (`runAction` 0x180F3FB20): 1, 2 and 12 load (0x180C206C0), 3 unloads (0x180C212A0).
    An ordinary scenario with a flag at +0x448 (`cScenarioProperties::vf27` 0x180CF9550) and no other button is treated the same; what sets it is not known, and the engine
    leaves it out. If there is still nothing, 0, disabled.
13. Always after those: 4 and 5, enabled if the next signal that way within 250 m is at stop (basic state 2, pro state 3);
    8 and 9, enabled if there are points that way within 250 m that are not locked; 10, enabled below 0.1 m/s if the train
    has another cab (consist.md, "Changing cab").

### When a coupling job is done
`cConsistOperations`, checked each update. "Listed" are the vehicle numbers of a target.
14. The targets of an instruction are looked at from the last to the first. With `OperationOrder` only the current one counts, one
    after another; else they can be done in any order. One is done once its condition has held for 1 s more.
15. The consist that holds the first listed vehicle is taken, then by operation:
    - `Marshall`: it has exactly the listed vehicles. With `TrainOrder` each is at its place in the list, or all are the other way round.
    - `AddToFront`, `AddToBack`: it is the driver's. Counted from that end of the train towards the driver's vehicle, all listed are there;
      with `TrainOrder` in the order of the list or the other way round. Front and back are as the driver faces; if the driven vehicle
      has a cab at each end, either end will do. That is `NumberOfCabs` of its `InteriorInterface` being `eDoubleCab` (1);
      `eSingleCab` (0) and `eNoCab` (2) take the side asked for. In front, the vehicles of a `Marshall` target already done count as well.
    - `DropOffRailVehicle`: every listed vehicle exists, in a consist that is not the driver's, at the place.
16. **At the place**: at least half the listed vehicles (rounded down, never below one) have every bogie on the target's marker.
    State 2 is a train made up as asked but not at the place, or for a drop-off, all listed vehicles still in the driver's train.
17. A coupling job only fails by being too late for a `Timetabled` target.

### The sign in the world
From reading the code, and as a player remembers it; no picture of the game to compare with.

18. It shows only while the left window does, so not with the map or a pause window either. (One flag more, on when a drive
    starts, can keep it hidden; what key changes it was not followed.) Hiding it forgets the target picked.
19. Its pictures are in `IDO_Marker_Icons1` (1024 × 1024): a disc with the job on it, and below it a triangle on its tip.
    The tip is at the target's place on the screen: where the marker's own entity stands (its saved `cPosOri`), but for a transfer
    point the start of its first track property. Nothing in the world hides it.
    Disc by job, as shares of the picture (left, top): hand (.334, .335) for a stop; pointing hand (.666, .334) for a stop with a `MinSpeed`
    over 0; walker (.335, .003) for passengers; pump (.003, .003) for coal, diesel and
    water; wagon (.665, .003) for other freight; coupling (.002, .334) for a coupling job;
    the hand too for a load at a place that serves no cargo. Triangle (.667, .667) to (.995, .995).
20. Disc and triangle are both w wide, w = W · (0.0125 + 0.1125 · t), t = (10⁸ − d²) / 9.999·10⁷ kept within 0 and 1; W is the
    screen's width and d the metres from the camera. So 1/8 of the screen up to 100 m, and a tenth of that from 10 km on.
21. The target's name and under it the distance are written in white, font 15, at every distance, without a shadow. They are
    centred across, and the top of the first line is at the disc's middle (`DrawText` with `DT_CENTER` and an empty rectangle there).
22. The distance is along the way the dispatcher found: from the node the current target's way is at, to the last node of the
    marked target's. Under 100 m "%d m" (rounded), else "%.2f km"; in miles under 0.1 "%d" feet, else "%.2f" miles. The unit is the HUD's.
    There is no upper limit.
23. With the place behind the camera, or the sign wholly outside the screen, an arrow alone shows at the edge that is nearer to it,
    0.05 · the screen's height in size: (.5, .832) to (.662, .995) points left and is mirrored for right, (.5, .666) to
    (.662, .829) points up and is mirrored for down.
    The left edge of an arrow for up or down is at the place's x, kept within 0.05 · the height and the full width, so it can
    leave the screen on the right. A place behind the camera only gets the left or right one.

## Timing
Every frame while shown. The drive is not paused.

## Edge cases
- A scenario with no driver instructions has the name and briefing and an empty list.

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| 1 | `kWin::cDriverInterface::toggleTaskList` | 0x180DBEDA0 | |
| 2 | `cScreenDrive::showModal` | 0x180D97290 | case 1 |
| 4–8 | `kWin::cTaskList::rebuildList` | 0x180F3A6F0 | |
| 6, 7 | (unnamed), `addSentenceOneName`, `addSentenceTwoNames` | 0x180F3B650, 0x180F3CB20, 0x180F3CEC0 | sentence, times |
| 6 | `cTextElement::vf8` | 0x18114C440 | colours are stored B, G, R, A |
| 9 | `kWin::cTaskList::showTargetOfLink`, `cInteractiveDriverOverlay::setTarget`, `drawTarget` | 0x180F3B1D0, 0x180F05510, 0x180F05530 | |
| 9 | `cSmoothListBox::addItem`, `selectItem`, `vf66` (sends message 4099 on every selection) | 0x1807F5420, 0x1807F5A10, 0x1807F7A90 | `cTaskList::sendMessage` answers it with `showTargetOfLink` |
| 9, 18 | `cInteractiveDriverOverlay::update`, `onShowWindow` | 0x180F05490, 0x180F05310 | drops the picked target; no time limit |
| 18 | (unnamed) of `cScreenDrive` | 0x180D97A50 | shows and hides the windows; the overlay is +0x1B8, the flag +0x22B |
| 18–23 | `cInteractiveDriverOverlay::vf4`, `drawTarget` | 0x180F05390, 0x180F05530 | which target; all of the drawing |
| 21 | `cFontRenderer::vf19`, `vf15` | 0x18094A980, 0x1809499F0 | the words at a place in the world; flags 1 and 0x100 |
| 19 | (unnamed) | 0x180F06860 | which disc; the discs' places from 0x1816B3C30 on |
| 22 | `DispatcherV1::cSearchPath::vf11`, `vf13` | 0x180877E50, 0x180877EB0 | current and last node; the way is target +0x120 |
| 10 | `kWin::cContextSensitiveMenu::rebuildIcons` | 0x180F3E820 | |
| 11–13 | `kWin::cContextSensitiveMenu::collectActions` | 0x180F3EAE0 | |
| 13 | `findJunction`, `isSignalAtDanger`, `canCycleCab` | 0x180F3FD10, 0x180F408D0, 0x180F40CC0 | |
| 10 | `kWin::cContextSensitiveMenu::runAction` | 0x180F3FB20 | |
| 14 | `cConsistOperations::UpdateTargets`, `UpdateTarget`, `CheckTarget` | 0x1808C4250, 0x1808C29F0, 0x1808C30B0 | |
| 15 | `cConsistOperations::IsConsistMarshalled`, `IsVehicleAtTargetIndex` | 0x1808C4770, 0x1808C3FB0 | |
| 15 | `cConsistOperations::AreVehiclesInFrontOfDriver`, `AreVehiclesBehindDriver`, `IsInMarshalledTarget` | 0x1808C4F30, 0x1808C5100, 0x1808C52C0 | only the first asks the third |
| 15 | `cConsistOperations::AreVehiclesDroppedOff`, `cConsist::ContainsRailVehicle` | 0x1808C49C0, 0x180C26A00 | |
| 15 | `cConsistOperations::GetNumberOfCabs`, `cControlContainer::GetNumberOfCabs` | 0x1808C4D30, 0x180BAED40 | the blueprint's `NumberOfCabs` |
| 16 | `cConsist::IsAtDestination` | 0x180C26120 | |
| — | `cDriverInstructionTarget::getState`, `setState`, `getRailVehicleNumbers` | 0x1808A1CE0, 0x1808A1B20, 0x1808A1EF0 | |

## Open questions
- The scenario manager adds an offset to the times of rule 7; what sets it was not followed.
- How the windows scale with the screen, and what a briefing too long for the window does.
- The texts have colour 0 in their dialogs; taken as white.
