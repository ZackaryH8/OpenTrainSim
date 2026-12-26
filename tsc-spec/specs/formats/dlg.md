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

A tagged record is its stored type and the record. Style bits: 0x100 text to the left, 0x200 to the right, neither in the
middle; 0x1000 a black copy at +1, +1; 0x2000 dots for what does not fit. An alpha of 128 is solid.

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
- LIST, LBOX, EDIT, COMB and the rarer kinds. Scaling is up to each screen (one case: [route-map.md](../route-map.md), rule 21).
