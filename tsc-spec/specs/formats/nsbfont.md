# Bitmap fonts (`data/font/*.bin`)

Status: draft
Evidence: 10 files; three read in full.

## Purpose
Glyph positions for a font texture. **Same `.bin` extension, but not SERZ**: check
the first bytes, not the extension.

## Layout, in order (little-endian, i16 = signed)
1. Magic `NSBFont` + zero byte, then 8 filler bytes (0xCC).
2. u16 = 1 (version?), u16 glyph record count, u16 number of styles.
3. Per-font metrics: seven u16 values, partly understood. The first looks like line
   height (28 where glyphs are 21–28 pixels high).
4. Glyph records, 20 bytes each:

| Field | Type |
|---|---|
| character code | u16 |
| style index | u8 |
| filler | u8 |
| unknown (small signed numbers) | 2 × i16 |
| left, top, right, bottom in the texture, pixels | 4 × u16 |
| space before | i16 |
| advance | i16 |

5. Per style: three 32-bit values, unknown.
6. Per style: zero-terminated texture name, the [.TgPcDx](tgpcdx.md) beside it.
7. A final zero byte.

With two styles each character has one record per style, in pairs. Filler bytes are
uninitialised memory; never test them.

## Open questions
- Metrics, the unknown pair (kerning? offset?), the per-style values.
