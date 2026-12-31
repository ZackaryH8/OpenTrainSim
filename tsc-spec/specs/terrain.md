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

## Levels
Evidence: IDA (`cLandscapeTextureManager`, 0x180a6c000–0x180a7e000) and the shipped `dev/Shaders/TexBlend.fx`.

The game does not mix the layers per pixel. It keeps 8 *levels* (`Init` argument 3), each a square texture
("shell") of mixed ground that moves with the camera. Level `l` (0 finest) is a window `32 · 2^l` m wide, so level 0 is
32 m and level 7 is 4096 m, whatever the shell size (1024 texels at the best quality, 512 below it, `cTerrainTextureManager`
quality switch). A level's texels are the pictures at their mip level `l`.

- **Window:** the camera is kept in 1/32 m (`units = trunc(32 · metres)`). Level `l`'s window starts at
  `((units >> l) − 512) & ~15` of its own texels (arithmetic shift, 16-texel steps) and is 1024 texels wide
  (`sLandscapeShell::UpdateWindow`). The window is centred on the camera within 16 texels.
- **Drawing** (`DrawLevel`, called from the "Near Terrain" pass for `l = 7` down to 0): each level is drawn over the
  ground with alpha blending. The widest is drawn with `BasicDeferred`, the next ones with `ModT1Deferred`, the nearest
  `v` with `ModT1DetailDeferred`. `v = 1` with two levels, otherwise `2` at quality 0 and `3` at quality 1 and 2 (the
  value at `0x1816583FC`; the start-up default is 2).
- **Fade:** alpha is the `FadeTex` alpha at the window's own UV (0..1 across the window): a 512 × 512 texture made by
  `cLandscapeFadeTexture::Create` as `clamp((0.48 − r) / (0.48 − 0.354), 0, 1)`, `r` the distance from the middle in
  window widths (`0x18127cbe4`, `0x18127cbe8`). So a level is opaque within `0.354 · 32 · 2^l` m of its centre
  (11.3 m, 22.7 m, 45 m, …) and gone beyond `0.48 · 32 · 2^l` m (15.4 m, 30.7 m, 61 m, …). The widest level
  (`BasicDeferred`: `lerp(distant, level, fade)`) fades into the distant terrain texture from 1.45 km to 1.97 km.
  Bands of neighbouring levels do not overlap, so at most two levels show at a point.

### Distant terrain texture
`cTerrainTextureAtlas` (`CreateResources` `0x180a00470`) is a 2048 × 2048 `X8R8G8B8` texture, 8 × 8 slots of 256 pixels,
each slot an 8192 m block of the route, so it covers 65536 m and wraps (slot = block index mod 8). It is built with
`AtlasTextureGenerator.fx`: a slot is filled from the route's own baked picture `Routes\<route>\Terrain	extures	ile_XX_YY`
if there is one (made by the route editor's "Generate Distant Terrain" dialog, which also runs
`ConvertDDSToTg.bat`), otherwise with the **empty colour**, which is the terrain blueprint's `DistantTerrainColour`
(`WinterDistantTerrainColour` in winter, season 3) as red, green, blue, 1, with no conversion.
UV of a point at route metres `(x, z)`: `u = (x + 32768) / 65536`, `v = −(z + 32768) / 65536` (`TextureScale`
`1/65536, −1/65536`; `TextureOffset` is the far-origin tile `−32` and `+32`), wrapped.
No route installed here has a `Terrain/textures` folder (checked in all loose routes and all five `MainContent.ap`), so
every one of them shows the empty colour. A blueprint without the fields takes those of `Kuju/RailSimulatorCore/Environment/Terrain/Default.bin`: summer
`0.4157 0.3647 0.2157`, winter `0.7020 0.7176 0.7059` (the ATS blueprint has `0.3098 0.3020 0.2863` for summer).
The route's `DistantPatches` folder (separate distant meshes, "Distant Terrain" pass of `cTerrainManager`, effects
`DistantTerrain.fx`, `LitDistantTerrain.fx`, `TexturedLitDistantTerrain.fx`) is also absent from every installed route.
- **Mip bias** of the sampler of a level's texture: `−1` with detail (`ModT1Detail`), `−2` in `ModT1`, `0` in `Basic`.
  The shell has at most 5 mip levels (`sLandscapeShell::Create`: `log2(size) − 4`, clamped to 1..5).
- **Detail** (`ModT1DetailDeferred`): `dev/textures/detaillow.dds`, 256 × 256 DXT1 with mips, wrapped, UV =
  (x, z) metres × **0.24** (`0x18127cbe0`, stage 2 of `SetTextureTransform`; no offset), so it repeats every 4.17 m.
  It is added signed to the albedo, before lighting in the deferred techniques: `rgb += detail.rgb − 0.5`. The
  sampler gives only a magnifying (linear) and a mip (linear) filter, so a minifying filter is nearest. In the forward
  `ModT1Detail` it is added after lighting. The `…CloudsDeferred` techniques are not in `TexBlend.fx.o`.
- The `FadeTex`, `TexTransform0` (level texture, `2^(7−l) / 4096` per metre) and `TexTransform1` (the window) are set per
  level by `SetTextureTransform`.

## Flora
From IDA (`cProceduralFlora`) and the game's `dev/Shaders/ProcFlora.fx`. No installed route has it, so nothing was compared with the running game.
A palette texture has `FloraIndex` and `FloraDensity` (0 where nothing grows), and the terrain blueprint names a picture,
`ProceduralFloraTextureID`: a 4 by 4 atlas whose pictures `FloraIndex` counts from 0, row by row (Muenster-Bremen: 12 is grain, 13 maize, 14 rape).

1. **Where**: blocks of 8 m on the world's grid, 32 by 32 around the camera; drawn if the middle is within 90 m of it (height counts: half way
   between the lowest and highest tuft plus 1 m).
2. **What**: each corner of the block, in the order (0,0), (0,8), (8,8), (8,0) as x, z, takes its strongest texture (the first of equals). If one of
   the four has no flora, the block is bare. The mean density picks a class: the first of 0.2, 0.4, 0.6, 0.8, 1.0 that is not below it; above 1.0 the block is bare.
3. **Tufts**: each class has one template, the same in every block, made with C's `rand` after `srand(0)` (R = rand / 32767). First 64
   numbers, one for each square metre, x first: something grows where 0.5 · class ≥ R. Then for each of those, in order:
   - corner, by R · sum of the weights max(0, 1 − distance from (x/8, z/8) to the corner in blocks). It gives the picture and a factor for the height: 0.8, 1.2, 0.8, 1.2;
   - place x + R, z + R; height 0.8 + 0.4 R; half width 0.8 + 0.4 R; turn R · π/2; brightness 1 − 0.3 R;
   - five times rand & 3: which sway moves the top of the middle and of the four edges.
4. A tuft is two crossed cards with the whole picture on each. It stands level at the terrain's height at its middle.
5. **Sway**: w grows by wind speed · 10 · seconds. Tops with 1, 2 or 3 move by (sin aw · sin bw, cos aw · cos bw) · c in x and z, with a, b, c =
   0.08, 0.01, 0.12; 0.01, 0.02, 0.05; 0.07, 0.08, 0.08 m. Those with 0 stand still.
6. **Look**: picture × brightness × global light colour (environment.md rule 42). Alpha is whole up to 30 m from the camera and gone at 80 m. Blended, the furthest
   blocks first, no fog. The `LOW` technique writes no depth.
7. **Season**: the texture library's variants (formats/tgpcdx.md); nothing in winter.
8. **Holes** ("Holes" below, rule 1; `cTunnelComponent`) keep the blocks they reach into bare. The original fills its map of
   blocks triangle by triangle; which it takes at the very edge was not worked out. Nothing else does: grass grows through track that lies on the ground.
9. Only with option 28 `DetailProceduralFlora`. The engine has no such option and always grows it.

| Rule | Function | Address |
|---|---|---|
| 1 | draw; block of the grid | `0x18096ff20`, `0x18096f6c0` |
| 2, 8 | fills a block | `0x180971530`; `LandscapeGrid_GetTopTexture` `0x180a767d0` |
| 3, 4 | templates; one tuft | `0x180972090`, `0x180974160`; classes `0x1808ce650`, 0.5 `0x18096eeb0` |
| 5 | update | `0x18096f6c0` |
| 6 | sets the light | `0x180776650` (`cLightManager::vf34`) |
| 7 | season | `0x180971330`, `0x18083a6e0` |
| 8 | `cTunnelRenderer::addTunnel`; map | `0x18094eaa0`, `0x18094f8b0`; rectangle `0x1809e8b50` |
| 9 | option | `0x1805e6500` |

## Holes
Evidence: static analysis of `GameManagerVC64.dll`; the loose scenery tiles of the installed routes (74 routes have
holes; no `GlobalScenery` or scenario among them does). Archives were not searched.

A route cuts its ground open for underpasses, tunnel mouths and water that lies lower than the ground around it.
Nothing about it is in the height or mix tiles. The builder places a "TunnelHole" (`cTunnelBlueprint`): a
`cDynamicEntity` in the scenery tile with a `cTunnelComponent` (`Width`, `Length`) and a `cPosOri`, and no model.

1. The hole is a rectangle centred on the object: half the width each way along the object's X, half the length along
   its Z, as with [water](water.md). A width or length that was never set (the largest f32) makes it 5 m by 5 m (water: 10 m).
   The `Scale` of its `cPosOri` does not count.
2. It is seen as two triangles from straight above. **Its height does not count**, nor does that of the ground: whatever
   ground is above or below the rectangle is gone.
3. The ground mesh itself is cut. For each patch of 256 m (20 by 20 of them around the camera) every ground triangle that
   meets a hole triangle is split along the hole's edges, and the pieces whose middle is inside are left out. So the edge
   is exact and does not follow the 8 m cells. New corners lie on the old triangle and keep its slopes.
4. Only the ground is cut: scenery, track, roads, lofts, decals and water in the hole stay.
5. **Only the near ground is cut.** The far ground (beyond 15 by 15 patches round the camera, about 1.9 km each way) is
   another mesh, 1024 m a patch and 2.5 m lower, which is drawn whole.
6. A hole that is selected in the editor is not cut but shown with the texture `TunnelHole`.

A hole reaches onto neighbouring tiles; the largest one seen is 413 m long.

## Open questions
- Which diagonal splits a cell into triangles.
- The baked `tile_XX_YY` pictures of the distant atlas: their file type (`.TgPcDx` through the texture library, as the batch file suggests), the meaning of `XX_YY`, and the `DistantPatches` meshes. No installed route has either.
- `BeginDraw` sets stage 2 to scale 2.0 once per frame; the level draws replace it with 0.24.
- Whether a level's valid rectangle (`+0xD0..+0xE8` doubles) is smaller than its window while it is still filling.
- What the options `0x1816583FC` (0, 1, 2) are called in the settings, and whether the game's menu can set it.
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
| Level draw, techniques | `cLandscapeTextureManager::DrawLevel` | `0x180a6eeb0` | detail levels, stage transforms |
| Stage transform | `cLandscapeTextureManager::SetTextureTransform` | `0x180a73540` | scale, offset; detail 0.24 at `0x18127cbe0` |
| Fade texture | `cLandscapeFadeTexture::Create` | `0x180a7d3e0` | radii at `0x18127cbe4`, `0x18127cbe8` |
| Effect and detail file | `cLandscapeTextureManager::LoadEffect` | `0x180a6d680` | `detaillow.dds`, `texblend.fx.o` |
| Window of a level | `sLandscapeShell::UpdateWindow` | `0x180a7a950` | `& 0xFFFFFFF0` steps |
| Shell textures | `sLandscapeShell::Create` | `0x180a7a780` | R5G6B5, 1–5 mips |
| Levels, sizes | `cLandscapeTextureManager::Init` | `0x180a6cbb0` | 8 levels, 4096 m at the widest |
| Hole 1: corners | base of `cTunnelComponent` | `0x1809e8b50` | the same as for water; the matrix is `cPosOri::vf24_o40` (`0x1808fa7b0`), without the scale |
| Hole 1: unset size | `cTunnelComponent` | `0x180994290` | width +0xC8, length +0xCC |
| Holes 1, 6: hands the corners over | `cTunnelComponent` | `0x180994ff0` | two triangles, or the editor's texture |
| Holes, list | `cTunnelRenderer::addTunnel` | `0x18094eaa0` | number of points is a multiple of 3 |
| Hole 2: triangles without height | `cTunnelRenderer` | `0x18094fd40` | called for those not yet cut (`0x18094ea00`) |
| Hole 3: cut | near terrain | `0x180927930` | patches of 256 m; splits a triangle with `0x18092b710` |
| Hole 5: near and far ground | `cTerrainManager` | `0x1809223a0` | patches at +88 (cut) and +3288 (whole) |
| Holes, grid of cells | `cTunnelRenderer` | `0x18094f8b0`, `0x1809500e0` | 0.125 per metre; keeps the grass away ("Flora", rule 8) |
