# Try by hand in the window

Only tested headless or by screenshot:
- C01: click and drag through a Class 166 cab (then capture a throttle drag: does it raise `OnControlValueChange`?)
- Cameras: every view's arrows, right-button look and wheel (only screenshots so far), against camera-input.md
- E10: a bogie on a tight curve
- E45: watch the couplers from the coupling camera (6) while a hauled train starts and stops: any jitter?
- E46: couple and uncouple with the mouse from the outside cameras (the pointer's shapes), with Ctrl+Shift+C, and with the F1 buttons:
  Uncouple, then a click between two vehicles on the HUD's train; hear the coupling sound (all tried headless, clicks in tests only)
- E11: setup, pause and settings screens: mouse, wheel, search, F11, full screen (keys and clicks tried in Xvfb)
- Route map (key 9): the pointer's shapes, the list's scroll bar and ticks, free roam points (keys, clicks, drag tried in Xvfb)
- Task list (F1): long briefings, the scroll bar, the signal and points buttons (F1, a row, the wheel, Load Passengers and Close tried in Xvfb)
- E12: brake with `'`; also a vacuum train (Black Five and Mk1s), a Class 47 with a vacuum wagon (its loco brake must let go),
  and Class 66 container wagons: a light application grows to full along the train, as in the game (brakes.md)
- Level crossings: compare the bell and motor with the game by ear (level-crossings.md)
- Theatre indicator: see a letter on one in the window (only the script's `SetText` checked)
- Headlight glare at night, beside the game: size, the diagonal streak (`/`), lens ghosts and their hiding (lights.md rule 5)
- Smoke (particles.md): a diesel whose pack brings its own smoke settings, such as the AP HST, pulling away (the AP 156 is seen: Shift+C raises its "clag"); and the
  "Smoke and steam" setting changed while driving (the reach changes at once, the number of puffs when a vehicle or tile is loaded again).
- HUD, both styles: drag every lever, hold the horn, each button; the game's layouts on a diesel, an electric and a train with one
  lever for power and brake (only screenshots so far)
- Gamepad (hud.md): nothing tried with a real one; is the right stick's speed comfortable (Q156)?
- Changing cab: Ctrl+= and Ctrl+-, the F1 button, and the rear cab of an engine with two (Q154)
