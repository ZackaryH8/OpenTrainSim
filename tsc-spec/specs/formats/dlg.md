# Interface layouts (`.dlg`, `.dlg.ed`)

Status: draft
Evidence: headers and control tags of all 272 pairs; records from the game's `serialize` functions, tried on `2dMap*.dlg`.

## Purpose
Position and contents of older dialogs, screens and flyouts. Newer menus use Flash:
[standard-media.md](standard-media.md).

## `.dlg`, what is known (little-endian)
1. u8 = 1, u32 design width, u32 design height: 640 × 480 in 271 files, 1024 × 768
   in one.
2. u8 version, 2 to 4. Version 4 has a u8 after it, and versions 3 and 4 then an i32 (−1 in `TaskList.dlg`).
3. Layout name: u16 length + text. It equals the file name in about 40 % of files.
4. A control count, window settings, then the controls.
5. An `XDOC` (rich text) record is its version, a u8, then the common control part.

Each control carries a four-letter type stored reversed:

| Stored | Type | Count | Probable meaning |
|---|---|---|---|
| `IRPS` | SPRI | 5349 | sprite |
| `TTUB` | BUTT | 4355 | button |
| `TATS` | STAT | 2124 | static text |
| `DNIW` | WIND | 721 | window |
| `TIDE` | EDIT | 322 | edit box |
| `DILS` | SLID | 319 | slider |
| `TSIL` | LIST | 266 | list |
| `ORCS` | SCRO | 235 | scroll bar |
| `XOBL` | LBOX | 117 | list box |
| `BMOC` | COMB | 74 | combo box |

About 15 rarer types exist. Controls also hold an id, a rectangle, colours, text
(UTF-16) and image names with a UV rectangle.

## Records
Each starts with its own version byte (`v`), then what its kind adds, then the record it is based on. A string is a u16
length and the characters: `text8` one byte each, `text16` UTF-16. `[vN]` is only there from version N on.

| Record | Fields, in order |
|---|---|
| File | u8 1, u32 width, u32 height, u8 3, u32, text8 name, Control |
| GUI | v, i32 x, y, w, h |
| Sprite | v, u32 style, 4 f32 UV (u0, v0, u1, v1), u32 ARGB, [v3] f32, u8 has a texture, then text8 if so, [v4] text8, [v5] f32, [v6] u8, GUI |
| Window | v, u32 inset, 2 i32 origin, 2 i32 border, f32 zoom, u32 id, text16, u32 count + tagged children, u32 count + tagged sprites, Sprite |
| Control | v, u32 font, 8 u32 (the control to go to in each direction), Window |
| STAT | v, [v2] u8, u32 text colour, Control |
| BUTT | v, [v3] f32, [v2] text8 sound, u32 text colour, Control |
| SCRO | v, Control |
| SLID | v, i32 range: two lows, two highs, Control |
| SLBX | v, [v2] 4 f32 inner UV, 4 i32 border, u32, Control |
| LBSL | v, 3 f32 low, high, step, Control: a slider with a readout; child 100 is its SLID, 101 the readout |
| DRSL | v, 4 f32 low, high, step, seconds, Control: a handle that springs back (hud.md, rule 18); children as LBSL |
| PBTN | v, f32 pressure per second, then a BUTT record: a button that counts how long it is held (hud.md, rule 15) |
| MBTN | a BUTT record with one sprite per state |

A tagged record is its stored type and the record. Style bits: 0x100 text to the left, 0x200 to the right, neither in the
middle; 0x1000 a black copy at +1, +1; 0x2000 dots for what does not fit. An alpha of 128 is solid.
A button's sprites say by their style when they are drawn: 1 normal, 2 under the mouse, 4 pressed, 8 checked. In a control's own style, 2
makes a button stay down, and 0x80 makes its text a tooltip (on a STAT: a gauge).

## Control tree (from the HUD dialogs)
- A control's children are stored before its own trailing fields, so tags come in pre-order and
  rectangles in post-order. A stack over (tag, rectangle) rebuilds the tree.
- A rectangle is i32 x, y, w, h after two flag bytes (usually `01 01`), relative to the parent.
- A sprite is a leaf: from its tag, four f32 UV (u0, v0, u1, v1) at +9, u16 texture name length at
  +34, the name, 6 bytes, the flags and the rectangle. Textures are `data/textures/frontend/*.tga`.
- Other controls end with a 36-byte block starting `06`, with `10` four bytes on, then the flags and
  rectangle. A few windows do not fit this; not all of the record is decoded.
- The driving HUD is `DriverInterface.dlg` (full) and `DriverInterfaceMinimal.dlg`, 1024 units
  wide, with `HUD/<traction>.dlg` for the locomotive's controls. The top-level windows' places do
  not match the screen, so the game presumably moves them at run time.
- The minimal HUD shows the levers too: `HUD/Minimal.dlg` and `MinimalCombi.dlg` have throttle, reverser and brake sliders, each
  80 × 56 with a readout, side by side at x 8, 88 and 168 of a 380-wide strip, which belongs in the
  window at (390, 0) of `DriverInterfaceMinimal.dlg`.

## Lever readouts
Evidence: static analysis of `GameManagerVC64.dll` (HUD update 0x180eff7d0, widget setter 0x180f02420, notch chooser
0x180c41c50) and the blueprints of installed vehicles. Both the full and the minimal HUD do this.

1. A lever widget's id names its control (101 `Regulator`, 102 `ThrottleAndBrake`, 104 `TrainBrakeControl`, …). The
   virtual one goes first: `VirtualThrottle`, `UserVirtualReverser`, `VirtualBrake` or else `M8Brake`, and `Virtual…`
   for the rest.
2. The readout is a notch name if the control has no `cInteriorNotchedLever`, and its first
   `cInteriorIrregularNotchedLever` (any difficulty) has `RestInNotchedPosition` and `DisplayNotchName` true.
3. The notch: of the first two neighbouring entries, in file order, that the value lies between (either way round),
   the nearer one, the first in a tie. The last entry if there is no such pair. The lists are not always sorted.
4. Its name: for `cExtendedNotchData` the `LocalisedNotchName` (by `Key` in the `.lan` files, else the game's language, else
   English, else the first there is of German, Spanish, Polish, Russian, French, Italian, Dutch and the others: 0x1806ed4e0,
   0x1806edb50), never the `Identifier`; for plain `cNotchData` the `Identifier`.
   The language is Steam's, by a table (0x1805d64e0): german, spanish, russian, polish, french, italian, dutch, japanese
   `ja`, schinese and chinese `zh`, arabic `ar`; any other is English. Those without a field of their own are looked up in
   `Other` by the code. Steam's `appmanifest_24010.acf` has the name.
5. With no name, or an empty one, the widget writes its own template (`%d%%`): 100 × the value, and for
   `ThrottleAndBrake` and `SimpleThrottle` the range mapped to -100 … 100; `GearLever` the value itself. The number is cut
   off, not rounded. The reverser reads in percent too.
6. A named `cExtendedNotchData` notch also sets the colour of the readout's own sprite (transparent in the dialog) to
   its `Colour`, alpha 1 being solid: a patch behind the text, which stays white. Without a name, and for plain notches,
   there is none. Red, green and blue are as written (packed at 0x180f0174a, read back by the
   fill at 0x1807593d0): `Emergency` is (1, 0, 0), red.
7. A `cInteriorMultiRefLever` takes the notches of the control it refers to whose range holds the value (controls.md, rule 9a).
8. While `EmergencyBrake` is not 0, the `TrainBrakeControl` lever and its number stand at the maximum (0x180f015d9). The
   notch name still follows the real value.

So the text is per vehicle: tractive effort (`10 kN` … `290 kN`, `Z-Max` on the vR class 120 `_EL`, 101 and 185),
step numbers (vR 151, 218), speeds (vR 143), brake pipe pressure (`4.5 BAR`), or words. Vehicles without such
lists read in percent.

## `.dlg.ed`
Editor companion, one per `.dlg`: control names, mostly blank. Starts with u8 = 1.
Probably not needed at run time.

## Open questions
- LIST, LBOX, EDIT, COMB and the rarer kinds. Scaling is up to each screen (one case: [route-map.md](../route-map.md), rule 21).
- Lever readouts: we do not look up the `Key` of a notch name. None of the 231 installed vehicles with such names has one that
  is in the game's `.lan` files, and no installed pack has a `.lan` file, so nothing installed would read differently.
