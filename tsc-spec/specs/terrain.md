# Terrain drawing

Status: draft
Evidence: static analysis; byte statistics of the mix maps of 3 routes. Files: [formats/bin-route.md](formats/bin-route.md)

## Purpose
How the ground gets its textures. The route names a terrain blueprint (`cTerrainTextureBluePrint`). If that
is missing, the game uses `Kuju/RailSimulatorCore`, `Environment\Terrain\Default.xml`.

## Palette
`MixTex` is the palette, counted from 1. An entry names a base texture and one per season; an empty season
name means the base. With `Wang` = `eTrue` the name stands for eight files, ending `_A` to `_H`. The textures
are 256 × 256, uncompressed, and one picture covers one 8 m cell.

## Wang textures
A 32 × 32 table, repeated over the map, says which of the eight a cell shows. It is filled at random at
start, so that edges with the same colour meet, also where the table repeats. Inside the table a tile also
differs from the ones before it in X and in Y. Edge colours towards −Y, +X, +Y, −X:

| A | B | C | D | E | F | G | H |
|---|---|---|---|---|---|---|---|
| 0 3 1 2 | 1 2 1 2 | 0 3 0 3 | 1 2 0 3 | 0 2 1 3 | 1 3 1 3 | 0 2 0 2 | 1 3 0 2 |

## Textures at a grid point
Every height sample has up to four textures with a strength; the first has strength 0.

Automatic part, with h = height, g = sum of the absolute height differences to the four neighbours:
- If h is nearer to `MidToHighHeightPoint` than to `LowToMidHeightPoint`, or above it, the pair is (mid, high)
  and t = (h − MidToHighHeightPoint) · 64 / MidToHighThreshold. Otherwise it is (low, mid) with the LowToMid values.
  t is limited to ±63.
- r = (g − RockGradient) · 64 / RockThreshold. Both thresholds are at least 0.0001.
- The main texture of the pair is the second if t > 0, else the first.
- r > 0: rock, then the main texture at −r, left out from r ≥ 64.
- −64 < r ≤ 0: main texture, rock at r, the other of the pair at −|t|.
- r ≤ −64: main texture, the other of the pair at −|t|, left out at |t| = 63.

Painted part: if the first painted texture is not 0, the three replace the textures after the first. If
only one or two are painted, the automatic ones that they do not need to replace stay: two paint
places 3 and 4 if place 2 is in use; one paints place 4 if place 3 is in use, or else place 3 if place 2 is.

## Blending inside a cell
1. Collect the textures of the four corners. A corner without a texture that another one has counts as −64.
   Sort by palette number.
2. Strength at a pixel = the corners' strengths interpolated bilinearly + detail. Detail is −b modulo 32, where
   b is the blue byte of the texture's pixel.
3. Start with the first texture. Each next one is mixed in by (its strength − strength so far) / 16, limited to
   0–1. Where it is stronger, its strength becomes the strength so far.

## Open questions
- Which diagonal splits a cell into triangles.
- The added detail texture (`dev/textures/detaillow.dds`) near the camera, and the distant texture.
- Does the palette number of an automatic texture beyond the palette fall back to anything?

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| Palette, file names | `cTerrainTextureManager::onChangeMixTextures` | `0x1808f2ea0` | seasons, Wang endings |
| Wang table | `cLandscapeTextureManager::ChooseWangTiles` | `0x180a73870` | edge colours at `0x1816582e0` |
| Automatic textures | `LandscapeGrid_FillAutomaticMix` | `0x180a77100` | parameters set by `LandscapeGrid_SetAutomaticRules` `0x180a751b0` |
| Painted textures | `LandscapeGrid_ApplyPaintedMix` | `0x180a77570` | unpacking of the u16 |
| Corners | `LandscapeGrid_GetCellLayers` | `0x180a75f90` | −64, sorting |
| Blending | `LandscapeTexture_DrawCell` | `0x180a7bc80` | strengths and mixing |
| Detail from blue | `LandscapeMixTexture_Load` | `0x180a7ca80` | |
