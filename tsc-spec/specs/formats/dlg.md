# Interface layouts (`.dlg`, `.dlg.ed`)

Status: stub
Evidence: headers and control tags of all 272 pairs.

## Purpose
Position and contents of older dialogs, screens and flyouts. Newer menus use Flash:
[standard-media.md](standard-media.md).

## `.dlg`, what is known (little-endian)
1. u8 = 1, u32 design width, u32 design height: 640 × 480 in 271 files, 1024 × 768
   in one.
2. Two bytes: flag, and a number that varies from 2 to 4 (4 with the first flag 0,
   usually).
3. Layout name: u16 length + text. It equals the file name in about 40 % of files.
4. A control count, window settings, then the controls.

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

## `.dlg.ed`
Editor companion, one per `.dlg`: control names, mostly blank. Starts with u8 = 1.
Probably not needed at run time.

## Open questions
- Full control record, anchoring and scaling on other resolutions.
