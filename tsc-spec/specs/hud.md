# Driver's HUD and gamepad

Status: draft
Evidence: static (IDA), the `.dlg` files and vehicles that are installed, and the pictures in the official Short User Guide
(pages 7, 11 and 12; from a version with Arial in place of Exo). Checked on 2027-01-01 against two pictures of the running game at
1920 × 1080 (full and minimal, under Proton).

## Purpose
What the HUD of `Dialogs/DriverInterface.dlg` (full) and `DriverInterfaceMinimal.dlg` shows, what the mouse does to it, and
what a gamepad does. The file format is in [formats/dlg.md](formats/dlg.md), which also has the lever readouts.

## Which layout
The two frames host a second dialog, `Dialogs/HUD/<name>.dlg`, in their window 100. Its name is chosen once per driven vehicle:

1. The vehicle's own `HUDControlsPath` (full) or `MinimalHUDControlsPath`, if given. `HUDControlsTexturePath` is the picture
   those use, and a control's `HUDControlID` (500 and up) is the number by which they know it.
2. Full: by the interface the first engine answers to.

   | Engine | Layout |
   |---|---|
   | Diesel with gears or hydraulic, `GearBox` of its first power unit not `Automatic` | `DieselGeared` |
   | Any other diesel | `DieselElectric` |
   | Electric | `Electric` |
   | Steam | `Steam` |

3. Minimal: `Minimal`, or `MinimalGeared` for the first row of the table.
4. With a `ThrottleAndBrake` control: the same name with `Combi` (`DieselElectricCombi`, `ElectricCombi`, `MinimalCombi`,
   `MinimalCombiGeared`).
5. In simple mode: `DieselSimple`, `ElectricSimple`, `SteamSimple`, `MinimalSimple`.

## Controls by number
A widget's id says what it shows. 100 to 159 are controls of the vehicle by a table of names (from `Reverser` 100 to
`SimpleChangeDirection` 159); 500 and up are the vehicle's own; the rest are values of the HUD.

6. The name is replaced by the first of these the vehicle has: `Regulator` by `VirtualThrottle`; `TrainBrakeControl` by
   `VirtualBrake`, then `M8Brake`; `Reverser` by `UserVirtualReverser` (not `VirtualReverser`); any other `X` by `VirtualX`.
7. A gauge the vehicle does not have by its plain name is looked for with `PSI`, `BAR` and `INCHES` after it. The brake pipe
   (143 to 145) is `VacuumBrakePipePressure` on a vacuum-only vehicle, else `AirBrakePipePressure`, else
   `BrakePipePressure`. The cylinder (146, 147, 149) is `VacuumBrakeChamberPressure` or `TrainBrakeCylinderPressure`, else
   `LocoBrakeCylinderPressure`.
8. A widget whose control is not there is hidden.
9. What each kind shows of value `v` between minimum and maximum:
   - gauge (STAT with style 0x80): its first sprite is filled from the foot by the share `(v − min)/(max − min)`;
   - text: whole from 100, one decimal from 10, two below; a `%` in its template makes it the share in percent;
   - toggle button (style 2): down from half the range. Buttons without that style never look switched on;
   - multi-state button: picture number `v + 0.5`, cut off. The lights have as many states as their maximum says;
   - sliders: the handle at the share, **the maximum at the top**, for brakes too; the readout by formats/dlg.md.
10. Other ids: 1 speed, 2 diesel, 6 and 7 water and coal, 3 limit (red when over it), 8 what the brake does, in words, for 5 s
    after it changes (22 states, table 0x181698D30), 10 load or unload (rule 17), 20 to 22 the brake to take in hand, 25 and 26
    which one that is, as picture and words.
11. There is one brake slider for three brakes: 104 train, 105 engine, 106 dynamic. 20 to 22 pick one. A brake is not offered if
    the combined lever works it too: the engine's or the dynamic one when it is among the controls of the first multi-reference
    listing of `ThrottleAndBrake`, and all three in a vehicle whose name starts with `Class 377`. The dynamic brake is not
    offered with an `M8Brake`.

## Texts
Every text is one line, half way down its box, to the left, right or middle of it by its style, and **cut off at the edge of the
box**: style 0x8000 lets it run on and 0x2000 wraps it, which no text of the HUD has. The font is that of the nearest part
around it that names one (route-map.md, rule 22, has the sizes). Where none does (lever readouts, gradient) it is Arial 12 in the full
HUD and Arial 14 in the minimal one. A font's height in whole pixels is that of its `usWinAscent` + `usWinDescent`, not of its em. The times of the destination panel have seconds.

The layouts are for 1024 × 768 and are scaled by min(w/1024, h/768), 1.41 at 1080p; the bar stands at the foot of the window, in the
middle, 1440 px wide at 1080p. The dark band behind it always spans the whole window. **Texts grow only half as fast** (route-map.md, rule 22: 1.20 at 1080p), which is why they fit their boxes.

## The track profile
Window 101 (777 × 71 in the full layout), w × h below; "px" are pixels of the screen. Icons are parts of `trackprofile_icons.tga`.
25. The left edge is the rear of the train and the right edge 800, 1200, 1800 or 3000 m from there. All is to scale.
    These four steps begin at 0, 5, 10 and 20 m/s. It goes up a step above the next one's speed + 1 m/s and down below its own − 1 m/s.
    While the train's length + 200, 400, 600 or 1000 m (by step) is more than the step shows, it takes the next.
26. The line is at h·(1 − 0.15 − 0.5·height/range), pale (0.95), and ends at a buffer stop icon where the track does.
27. **Signals all look alike**: one icon with its three lamps lit, its middle at 0.225 h. The state is handed over but not used.
    Only the head (link 0) of a signal that faces the way the train goes and is `Stopping` is shown: no distants or
    repeaters, and none for the other direction. One without a blueprint counts as `Stopping`.
    Signals and limits also stand beside the train, from its rear on. Limits are those on speed signs if the route has
    `HasSpeedsigns`, without those that repeat the one before; else the places where the limit of the track changes. Those are exactly where
    the stretches of limit begin and end, however short.
    They are a yellow icon with its middle at 0.075 h, the figures in near-black. Both are 0.14 h tall and have a grey post
    from 0.01 h to 0.85 h, and to their right how far off they are.
28. Distances are from the front of the train, in miles or km without a unit: two decimals, one above 10, none when negative.
    One that would cover another moves to right under the nearest text that leaves it room.
29. Markers colour their stretch of the line, have their distance 11 px above its start, and their name at 0.835 h, moved
    right by the width of the gradient and 2. A name ends in "..." where the next one starts. Platforms have a dark station behind.
30. Vehicles stand on the line by even shares of the train's length, two for an engine and one for any other. The driven one
    is a red steam, diesel or electric engine, all others are green.
31. The gradient is at the bottom left, in the last seventh of the height, without a sign: `%4.1f%%`, `1:%d` (`0:0` when level) or per mill by the track rule.
32. These texts are Verdana 12 (Arial's look-alike under Proton, which has no Verdana), the gradient the font of the lever readouts. Tunnel mouths, whistle boards, points and stopping points
    have icons too (types 0, 5 and 6, and 0x180F0CCC0).

## The mouse
12. A locked control ignores the mouse.
13. Dragging a slider sets both the target and the value to the place between minimum and maximum. The movement flag is raised,
    so scripts hear of it through `OnControlValueChange`; a drag in the cab (cab-input.md) does not do that.
14. Letting go calls `IncreaseControlStop`: the lever settles as when its key is let go (controls.md, rules 9 to 11).
15. Buttons set the target to the maximum or the minimum; the emergency brake only to the maximum. **The horn is a pressure
    button**: while held its pressure rises from 0 to 1 by 1 a second (the file's figure), then falls back as fast, and the
    target follows the pressure. So it rests at 0, also for a horn that goes from −1 to 1.
16. The lights button (`kWin::cMultiStateButton`) shows its next picture at a click, the first after the last, and sets the
    target to the picture's number (0, 1, 2), whatever the control's range.
17. Load / unload: loads (`cConsist::LoadCargo`); if no vehicle began to, unloads.
18. A drag slider (DRSL, the readouts of the minimal HUD) is a spring handle: the further it is pulled, the faster the value
    moves, by the range in the file's `seconds` at full pull.

Buttons of the frame (`cDriverInterface::sendMessage`): 102 map, 103 task list, 105 action buttons, 106 screenshot, 107 pause,
111 cab, 112 and 113 external front and rear, 114 trackside, 115 passenger, 116 coupling, 117 yard, 118 free, 119 and 120 head
out left and right, 130 next seat or place of the view (in the cab: the next cab, consist.md "Changing cab"), 131 and 132 vehicle
before and after, 133 and 134 zoom. Not shown while driving: 205 score, 2100 field of view, 3002 to 3004 replay, 212 and 213 back.

## The destination panel
Window 301, filled by `UpdateDestinationPanel`.
19. 200 is the clock, 201 the target's name (the platform's if it has one) or `RS_TXT_NO_CURRENT_DESTI`.
20. One picture: 250 fuel, 251 passengers, 252 freight, 253 coupling, 254 stop, 255 waypoint (also a stop with `MinSpeed` not 0).
21. 202 is the distance, two decimals, `-` when not known. 203 is when the train is due and 204 when it will be there, `--:--` when
    not known. From state 3 on, 204 is when it did arrive.
22. The expected time is the scenario's start plus the planned arrival on the way that was found for the player's train
    (dispatcher.md): as if the computer drove it from here. Time skipped by the player is added.
23. 206 is the loading bar, only in state 4, with 100 inside it while it fills and 101 when it is full.
24. 1202 to 1204 are tooltips, 1205 to 1208 the words between the figures.

## Gamepad
An XInput pad, read while driving. Dead zones 7849 (left stick) and 8689 (right), triggers `(v − 30)/225`.

| Input | Does |
|---|---|
| Right / left trigger | `TrainBrakeControl` up / `Regulator` up |
| Right / left shoulder | `TrainBrakeControl` down / `Regulator` down |
| Left stick up, down | `Reverser` |
| Left stick beyond ±150 of 255 to a side | next HUD: full, minimal, none; again after it was under 50 |
| Left stick pressed | `Horn` |
| Right stick | looks round |
| D-pad up, down | `GearLever` (steam: water and coal) |
| D-pad left / right | `Wipers` / next brake in hand (rule 11) |
| A / X / Y | `AWSReset` / task list / next camera |
| B | closes a message, when let go |
| Start / Back | pause / map |
| Right stick pressed | crosshair |

25. Its names are turned into controls by `ResolveActionControl`, not by rule 6: `Regulator` is `VirtualThrottle`, else
    `ThrottleAndBrake`; `TrainBrakeControl` is the brake in hand (for the train's: `VirtualBrake`, `M8Brake`,
    `ThrottleAndBrake` the other way round, then itself).

## IDA references
Track profile: `kWin::cTrackProfile::update` 0x180F073C0 (25), `WalkAhead` 0x180F0A070 and `cTLOPropertyEnumerator::Enumerate`
0x180F11FC0 (what is shown; signals are case 5, signs 6, limits of the track 7 and 11), `cSignalComponent::IsStoppingSignal` 0x180AE3860 (27), 0x180F09B60 (26), 0x180F0AF80 with its tables from 0x18132A900 and
0x1816B3CC0 (27, 28), `AddTrackMarker` 0x180F0B840 (29), 0x180A1E960 (dots), `c2DMap::cLayer::moveTextOffOthers` 0x180A20560 (28),
0x180F0CF20 (30), `LoadTextures` 0x180F08790 and 0x180DE3F90 (31). Scale: `kWin::cArchive::ctor` 0x1807C70E0 (1024 × 768),
`cGUIComponent::vf5` 0x1807CB100, `cGraphicsEngine::getInterfaceWidth`. Fonts: `cFontRenderer::loadFont` 0x180948480.

| Name | Address | Notes |
|---|---|---|
| `kWin::cHUDControls::ChooseLayout` | 0x180efe220 | rules 1 to 5 |
| `cEngineSimDieselGeared::vf6_o232` | 0x180c025f0 | `Automatic` of the first power unit's gearbox |
| `kWin::cHUDControls::Update`, `UpdateControl` | 0x180eff7d0, 0x180f02420 | rules 7 to 10 |
| `HUD_FindControlNameWithUnit`, `HUD_GetBrakePipeControlName` | 0x180f03e80, 0x180f040e0 | rule 7; the cylinder 0x180f04240 |
| `kWin::cHUDControls::FindJoinedBrakes`, `ToggleBrake` | 0x180f02bb0, 0x180ef97b0 | rule 11 |
| `kWin::cGameRenderContext::vf9`, `kWin::cStaticText::render` | 0x180dc3c80, 0x1807d6810 | how texts are placed and cut |
| `kWin::cHUDControls::sendMessage` | 0x180efa2d0 | rules 12 to 17; messages 0x4024 state, 0x4026 pressure |
| `kWin::cPressureButton::update` | 0x1807efed0 | rule 15 |
| `kWin::cDragSlider::update` | 0x1807fa150 | rule 18 |
| `kWin::cMultiStateButton::sendMessage`, `SetState` | 0x1807ee3e0, 0x1807ee490 | rule 16 |
| `ResolveVirtualControlName` | 0x180efdfb0 | rule 6 |
| Control names by number | 0x1816b3a30, 0x1816b3710 | from 100 |
| `kWin::cDriverInterface::sendMessage` | 0x180dbd330 | the frame's buttons |
| `kWin::cDriverInterface::UpdateDestinationPanel` | 0x180dc0b50 | rules 19 to 24 |
| Gamepad buttons, axes | 0x180efcf60, 0x180efd7e0 | tables 0x18058f770 (diesel, electric), 0x18058fd80 (steam) |
| `ResolveActionControl` | 0x180f03380 | rule 25 |
| `kWin::cScreenDrive::CycleDriverInterfaceMode` | 0x180d97060 | |

## Open questions
- How fast the right stick turns the view (Q156 of the engine).
- The steam values: 5 to 7, 15, 16, 23 and 30 to 40.
- How far one click of the zoom buttons goes.
- When a click on the lights lowers the target, `cChildControl` slot 4 is called too (not identified).
