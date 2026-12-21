# Driving the game without a person

`drive.py` sends keys and clicks to the running game and takes pictures of its window, so that
captures can be made remotely. Needs X11, `xprop`, `xwininfo` and ImageMagick's `import`.
It worked with the game in its default window, at 1286 x 992.

## A capture run

1. **Back up first**: `Content/PlayerProfiles.bin`, the routes' `Scenarios` folders and `tsc-hook.ini`.
   A new Quick Drive replaces the last one, and the AP Class 156 empties `c156-telemetry.csv` when it loads.
2. Set `calls` in `tsc-hook.ini`. Leave out `GetControlValue` unless needed: it makes most of the file.
3. `../probe/install.sh`, then `drive.py launch`.
4. Menu clicks: Drive `110 530`, Quick Drive `117 193`, train `147 283`, route `147 393`,
   start and destination `302 405`, Start `820 590`. Loading takes 35 to 50 s.
5. Read speed and gradient as text while driving: `tq series <file> GetSpeed:ret GetGradient:ret --every 2 --from S`.
   This is cheaper than a picture.
6. `drive.py quit`, `../probe/install.sh remove`, restore the backup, rename the capture.

For a scripted scenario: Academy `444 535`, tab Tutorial `242 193`, pick a row, Start `820 590`. Standard scenarios are
under Drive, tab Standard `493 193`. Close a message box with its cross; some of them pause the game.

The game rewrites the Workshop scenario "2U21 Northampton to Crewe" at every start (new ids only), so a
difference there against the backup is normal.

Don't use Career scenarios (they change the player's progress), the Store, or steam trains.

## Class 166 keys

- `w:1` reverser forward, `q` acknowledge the alarm.
- One lever for power and brake: `a` up, `d` down, about 190% per second. `a:3` = full power.
- True coasting is only between -32% and -12%. From full power, `d:0.6` gives about -30%.

The AP Class 156 also needs the driver's key first: `shift+w:0.3`.

## A brake capture (G06)

For `specs/brakes.md`: the engine-side brake state is not a script call, so the brake probe reads the
car's own dials and republishes them as numbers.

1. Back up as above. In `tsc-hook.ini` set `calls = SetControlValue, GetSpeed, GetAcceleration, GetGradient, Get`
   (no `GetControlValue`, no `ControlExists`).
2. `PROBE=brake.lua ../probe/install.sh`, then `drive.py launch`; a Quick Drive in the three-car Class 166
   on a level route, the driver's key not needed. Remove with `PROBE=brake.lua ../probe/install.sh remove`.
3. Drive in steps, each held at least 20 s, writing down the time of each step (the game clock is the
   capture's clock, so note what you pressed and when):
   a. at rest, brake released: 30 s.
   b. at rest, `d` held until the lever is in the first brake notch, 20 s, then release to the start, 40 s.
   c. repeat b with each deeper notch in turn, up to full service (the script steps are 0.44, 0.72, 0.98).
   d. power up to about 40 mph on level track, then one notch of brake for 20 s, release for 40 s.
   e. from 40 mph full service to a stop, then release.
   f. from 40 mph the emergency position (the lever's last notch), to a stop, then release for 60 s.
4. `tq series <file> SetControlValue/P_cyl SetControlValue/P_mr SetControlValue/P_ctl GetSpeed:ret
   GetAcceleration:ret --every 0.5`, once per car with `--script TAG`.

## Memory

The game and IDA together nearly fill 8 GB. Watch `free -m`, and close other programs first.
