# Route map (the full-screen 2D map)

Status: draft (static; not checked against the running game)
Related Lua API: [Set2DMapSignalState](lua-api/Set2DMapSignalState.md), [Set2DMapProSignalState](lua-api/Set2DMapProSignalState.md)
Evidence: IDA, the stock `System/Map/map.xml`, `Dialogs/2013/FullScreenMapOverlay.dlg`, `en.lan`. No trace.

## Purpose
Key 9 covers the drive with a map of the track: points and how they are set, signals, the player's train, places and
the list of tasks. It can be moved, zoomed, and used to switch points. The drive goes on under it.

## Inputs
| Input | Units | Range | Source |
|---|---|---|---|
| Look of everything | px, 1:x | | `c2DMapBluePrint` the route names, else `Kuju/RailSimulatorCore/System/Map/map.xml` |
| Signal states | enum | −1 at first | the signal's script |
| Control modes | enum | 0, 1, 2 | signal blueprint `ControlMode`, signal `CurrentControlMode` (always 0 in play: [signalling.md](signalling.md), "Control mode") |

## Behaviour

### View
1. The width shown W is 0.1 to 100 km, 10 at first. With w and h the size of the screen in px, p = w / (1000 W) px per
   metre. A place is at x = ⌊w/2⌋ + p·east, y = ⌊h/2⌋ − p·north of the centre. North is always up.
2. The scale is 1:s with s = 2834.646 / p.
3. The centre and 1/W go to their targets, half of what is left each 0.05 s. While zooming at the pointer the place
   under it stays there.
4. A flight takes 1/0.6 s. With t from 0 to 1, the centre is (cos((t+1)π)+1)/2 of the way, and
   W = (√A·|sin πt|)² + (√W₀ + (√W₁−√W₀)t)², A being by how much the distance of the ends (east-west, or north-south
   times w/h, kept to 0.1 to 100 km) is more than the wider of the two widths, or 0.

### Sizes and fading
5. A size is `MaxPxSize` up to `ScaleAtMaxSize`, `MinPxSize` from `ScaleAtMinSize` on, straight between. s is raised to
   the first scale before it is lowered to the second (the stock track has them the wrong way round). Sizes are half
   of a picture's width and height.
6. A picture is solid up to `ScaleAtAlphaedIn`, gone from `ScaleAtAlphaedOut` on. Its middle is on a whole pixel.
7. Names, ids and distances fade over s 2000 to 5000, the task's label over 10 000 to 25 000.

### Layers
On black, from the bottom; in a layer lines come before pictures, and those before text.

| Layer | Content |
|---|---|
| 0 | Grid: from 1 m doubling while (half the diagonal / step) ≥ 24; each 8th, 4th, 2nd and other line has grey .75, .5, .25, .15; alpha .2, 1 px |
| 3 | Track, grey .7, `TrackDescriptor` wide. Tunnel ends, grey .75, 2 px: from 1.5 m beside the track 4 m out, then 2 m away from the tunnel. Two ends at one place cancel |
| 5 | The way points are set, `JctLineDescriptor` colour, its width added to the track's (rule 8) |
| 6 | The way of the train, (.5, .5, 1): the ribbon under its front, then whole ribbons each way until 3000 m are passed |
| 7 | Names of platforms, sidings and destinations: Verdana 12 along the marker, never upside down; drawn from 2000 m off screen |
| 8 | The stretches of those markers in the marker's colour |
| 10 | `ReversingPointDescriptor`, not turned, no text: where the way of the **player's** train turns round (rule 8a) |
| 11 | Mileposts with their number, whistle signs |
| 12 | Signals, turned; id (area, number) at `TextOffset` times the way it faces |
| 13 | Points: all in a free roam scenario, else those worked by hand. Highlighted under the pointer |
| 15 | The player's vehicles: true length, turned to 1 of 256 ways. Engines `PlayerTrain`, others `PlayerCarriage`. The service's name at the driven one |
| 16 | Other trains, always drawn: engines `AITrainDescriptor`, others `AICarriageDescriptor`; no name |
| 17 | Transfer points by `CargoType` with their names, stopping points |
| 18 | Portals with their names |
| 21 | The selected task at its place, Exo Bold 24, on seven black copies at a quarter of its alpha |

8. A leg is a length from one end of a ribbon; what is left goes on past nodes of exactly two connections. Turnout and
   three-way: 50 m of the connection the state picks. Single slip, state 0: 40 m of the first node's third
   connection; others: 25 m of each of the four ribbons at the middle node. Double slip, states 0 and 1: 40 m of
   both curves; 2 and 3: 25 m of the second connection of each of the four outer nodes.
   Turntables, traversers and road junctions draw no way and no points picture (their track is drawn as usual).
   * 8a. **Reversing points** (`c2DMap::drawTrackAndLinkedObjects` 0x18099C990): of the player's driver only (`cDriverManager::vf8` 0x180897CB0), for each
     target with `HandleOffPath` of each instruction with `Active`, every node of its search path that turns the train round, at the node's own place: the train's
     length + 30 m past the points (0x181195CF0), or the stop. Other trains have no marks. Not known: whether a mark goes once the train has turned; the engine drops it.
     The ways themselves are not drawn in play: `c2DMap::drawSearchPaths` 0x18099DAB0 serves the scenario editor's timetable view only.

### Signals
9. Only link 0 of a `Stopping` signal is drawn ([signalling.md](signalling.md), "Which signals the player is shown"), and **none in a career
   scenario** (`cScenarioManager::IsCareerScenario`). It is drawn where that link is on the line, not where its post stands; only the way it faces is
   the post's. The pro state decides if it is not −1, else the basic one. `SignalDescriptor` pictures:

| Pro state | Mode 0 | Mode not 0, current mode 0 | Current mode not 0 |
|---|---|---|---|
| 0 clear | AutoGreen | CtrlGreen | Failed |
| 1, 10 yellow | AutoYell | CtrlYell | Failed |
| 2, 11 double yellow | AutoDblYell | CtrlDblYell | Failed |
| 3 danger | AutoRed | CtrlRed | CtrlInactive, or CallOn if the current mode is 2 |

   Basic: 0 green, 1 amber, 2 red, anything else failed. The game's enum skips the value 4.

### Task list
10. Built each time the map opens: every target that is not `Waypoint` or `Hidden`, numbered. Several loads of one
    `PickUpFuelOrFreight` at one place are one row "(xN)" while more than one is left. The words are the
    `RS_TXT_WINDOWSMANAGER_INSTRUCTION_DESCRIPTION_*` texts: stop at, go via (`MinSpeed` not 0), pick up, drop off
    (by `PickingUp`), marshall, couple to the front or back (by `Operation`).
11. While open, a row turns into a tick or a cross once all targets of its instruction are over.
12. The first row still to do is selected. Rows scroll one at a time; what is left of a scroll halves in each 1/32 s.

### Mouse and keys
13. First opening: jumps to the selected task at 1 km. Later: where it was left.
14. Dragging with either button moves the map, from more than 2 px (|dx| + |dy|). Speed v goes half way to each
    movement. Held still, v halves in 0.7 s and is 0 under 0.5. Let go, the map moves v px a frame and v loses 100 px a
    second each second.
15. Wheel: W × 0.8 when turned forwards, × 1.25 backwards, at the pointer, over panels too.
16. A left click switches the points under the pointer. With Control it flies the map there at the same width and
    writes the latitude and longitude into the World Editor's navigation panel; the camera stays.
17. A right click, Back, key 9 and the HUD key close the map.
18. Show Task flies to the task at 1 km and stops following. A click on a row does so unless the train is followed.
    Centre Player starts or stops following the train: a flight at 0.5 km, then the centre stays on it. A drag stops it.
19. The zoom bar has 100 steps: W = 0.1·1000^(step/100).
20. Pointer: `cursor_junctionlever` over points, else `cursor_ctrlr_crosshair` with Control held.

### Screen
21. `FullScreenMapOverlay.dlg` is 1024 × 768, scaled by min(w/1024, h/768), in the middle; the task window goes to the left edge and
    the zoom window to the right one. Without tasks there is no task window, without a train no Centre Player.
22. A font of size c is c·k px tall, k = h/768, or 1 + (k−1)/2 above 1. Fonts 0–4 are Arial 10–18 by twos, 5–8 Exo 20,
    24, 30, 40, 9–17 Exo Bold 10–18 by twos, then 20, 24, 30, 40.

23. A place name wider than its box moves to the left at 90 px a second after 120 px of waiting, with copies of itself
    60 px behind. Other texts end with "..." in place of what does not fit. None of the texts round
    the map has a black copy under it. Button
    texts are centred between insets of 30 px. A pressed button is drawn 1 px right and down. The arrows of the bars take a
    step when pressed and every 0.333 s after that.
24. Without a task the first opening leaves the map at the route's origin, 10 km across.

## Timing
Every frame while shown. The drive is not paused. The HUD is hidden.

## Edge cases
- Alpha 0 or no texture: not drawn, and points like that cannot be clicked.
- `cLayer` can move a text down off others it would cover, but no layer of this map has that on (the HUD's track
  profile does).

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| 1–4 | `c2DMap::update` | 0x180999060 | targets, flight |
| 5–6 | `c2DMapBluePrint::cSpriteDescriptor::loadTextures`, `c2DMap::addSprite` | 0x1809aa170, 0x1809a2200 | |
| Layers | `c2DMap::render`, `drawGrid`, `drawTrackAndLinkedObjects` | 0x180999860, 0x18099d3c0, 0x18099c990 | |
| Layers | `cUberEnumerator::EnumerateRibbon`, `EnumerateProperty` | 0x1809a4550, 0x1809a46a0 | tunnels, items, signals (9) |
| 9 | `cScenarioManager::IsCareerScenario`, `Network::cNetworkRibbon::vf39` | 0x180c95890, 0x180b1c6d0 | called at 0x1809a4ccf (no signals) and 0x1809a4d97 (the place on the line) |
| 8 | `cUberEnumerator::Enumerate` | 0x1809a3450 | way lines and points pictures; junction slot `+0xC0` gates them |
| 6 | `c2DMap::drawPathAhead` | 0x18099fbe0 | |
| 7, 8 | `c2DMap::drawTrackMarker` | 0x18099f6a0 | |
| 15, 16 | `c2DMap::drawRailVehicle` | 0x18099ea10 | |
| 8 | `c2DMap::addRibbonLineForDistance` | 0x1809a1750 | |
| 21 | `c2DMap::drawObjectiveLabel` | 0x1809a0820 | |
| 10 | `kWin::cFullScreen2dMap::rebuildTaskList` | 0x180ef4a60 | |
| 11, 14, 19, 20 | `kWin::cFullScreen2dMap::update` | 0x180ef3700 | |
| 13–18 | `kWin::cFullScreen2dMap::sendMessage` | 0x180ef28d0 | |
| 16 | `kWin::cScreenFlyoutNavigation::setLatitudeLongitudeText` | 0x180dc7830 | |
| 18 | `centreOnSelectedTask`, `toggleFollowPlayer` | 0x180ef4640, 0x180ef4850 | |
| 12 | `kWin::cSmoothListBox::update`, `render`, `sendMessage` | 0x1807f4150, 0x1807f4590, 0x1807f4ae0 | |
| 20 | `kWin::cGameCursor::cGameCursor` | 0x180dc5d06 (inside) | numbers of the pointers |
| 23 | `kWin::cStaticText::update`, `render` | 0x1807d6510, 0x1807d6810 | modes 3 (dots), 6 (goes by) |
| 22 | `cFontRenderer::loadFont` | 0x180948480 | |

## Open questions
- Mileposts and whistle signs can each be hidden by a virtual call that was not followed.
- The task texts have colour 0 in their dialogs; taken as white.
- Which axis of an object is the way it faces: +Z is assumed.
