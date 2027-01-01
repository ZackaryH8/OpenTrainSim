# Asset blocks (areas of trees and grass)

Status: from IDA (static analysis); fields also seen in files. The rectangular blocks were compared with a picture of the running game:
the same hill is wooded and the same clearings and rows of trees show. Single plants were not compared.

There are two kinds: an area with any outline (**irregular**), described first, and a [rectangle](#rectangular-blocks), which is how most
forests are made. The irregular blueprint is `Editor\Irregular asset block.xml` (`cIrregularAssetBlockBlueprint`). It has no model: the placed
`cDynamicEntity` carries a `cIrregularAssetBlockComponent` that outlines an area to be filled when the tile is loaded.

## Fields
| Field | Meaning | Without it |
|---|---|---|
| `Point` | corners as `x y z 1`, from the object's origin along its axes | |
| `Triangulation` | `u32` indices into `Point`, from 0, three per triangle | |
| `Area`, `TriangleArea` | square metres of all, and of each triangle: Heron's formula in 3D, not seen from above | |
| `Density` | plants per km² (trees 20000–45000, grass millions) | 10000 |
| `AssetBP`, `AssetBP2` | blueprint IDs of what grows | |
| `Ratio` | share of the plants that are the first (0.5 in every block seen) | 0.5 |
| `ScaleVariance` | −0.5 to 0.6 seen | 0 |
| `RandomRotations` | | on |
| `ThiningLods` | far away fewer plants instead of simpler ones | off |
| `Offset` | plants moved by hand: `cOffsetElement` with `Index` and `Offset` (metres along the object's X and Z), by rising index | |
| `Seed` | `i32`; −1 becomes the time of day on loading, so such a block differs each time | −1 |
| `CastShadows` | | |
| `Distribution` | only `Random` seen; no use found | |
| `Radius`, `Centre` | a bounding sphere | |

## Planting
1. Count = floor(`Area` · `Density` / 1e6 + 0.5). None with fewer than 3 points, or if the first model is missing. No upper limit.
2. Random numbers: s = 214013 s + 2531011 modulo 2³², beginning with `Seed`; r = ((s >> 16) & 0x7fff) / 32767 (Microsoft's `rand`).
3. Each plant takes five in this order: p, r2, r3, r4, r5.
   - p · `Area` picks the triangle: go through them in file order and take each one's area off while more than that is left; at the latest the last.
   - q = √r2; x and z = (1−q) A + (1−r3) q B + r3 q C, plus its `Offset`.
   - Height: 1 + r4 · `ScaleVariance` times as high. The width stays.
   - Turn: 2π r5 about its own Y. r5 is taken even without `RandomRotations`.
4. It stands on the terrain (between the 8 m points) at its place in the world. Turn, then stretch, then the object's whole matrix with its
   turn and scale. Tracks and roads do not keep plants away.
5. Only with a second model: after all plants, one more number for each; above `Ratio` it is the second kind.
6. Planted is only the geometry of the blueprint's own `cSceneryRenderBlueprint`, no children. At most 8 materials are looked at, first those
   of the first model and then those of the second. Those whose name begins with "shadow" and those with a `FrameAlphaMode` are left out.

## Rectangular blocks
The blueprint is a `cAssetBlockBlueprint` and has no model either; the placed object carries a `cAssetBlockComponent`. Its fields are those
above, but for these:

| Field | Meaning | Without it |
|---|---|---|
| `Width`, `Length` | W and L: metres along the object's X and Z. The origin is the middle | with no `Width`, this and the density are the blueprint's `Width`, `Height` and `Density` |
| `Distribution` | `UniformRandom`, `Random` or `AngularRandom` | `UniformRandom` |
| `Density` | as above | 0 |

It has no `Point`, `Triangulation`, `Area` or `TriangleArea`. What is not said here is as for an irregular block. s and r are as in rule 2; b is
the lowest byte of s >> 16 (0–255).

1. n = floor(W · L · `Density` / 1e6 + 0.5); none below 1.
2. Where a plant stands, before its `Offset`:
   - `Random`: two numbers, x = (r1 − 0.5) W, z = (r2 − 0.5) L.
   - `AngularRandom`: two numbers, a = 2π · 32767 r2 / 65535, x = cos a · (r1 − 0.5) W, z = sin a · (r1 − 0.5) L: an ellipse, denser in the middle.
   - `UniformRandom`: a grid of cells with the side h = ½ √(W L / n), so nx = floor(W / h + 0.5) by nz = floor(L / h + 0.5). The steps are
     dx = W / (nx + 1) and dz = L / (nz + 1). Each four cells in a row, counted along X first, get one plant, and so do the one to three left
     over: nx · nz / 4 plants rounded up, not n. Three numbers: the lowest two bits of the first say which of the four, at column i and
     row k; x = i dx − (W/2 − dx) − 256 dx / (512 − b2), and z the same with k, dz, L and b3. The number that `Offset` goes by is that of the plant.
3. Then two more numbers for each: it is 1 + (b − 128) · `ScaleVariance` / 255 times as high, so higher or lower by up to half the variance,
   and turned by 2π · 32767 r / 65535, which is never more than half a turn.

In the engine: a block with no `Width` has no plants (none of 31990 in one large route is without).

## Detail
One level goes for the whole block. It is the first whose distance D puts the camera inside the box around the plants' origins grown by D on
every side, up and down too; if none does, the block is not drawn. The box is not turned with the object. `DetailViewDistance`, zoom and
depth in the picture play no part.
- Without `ThiningLods`: D is twice each LOD distance of the model.
- With it: the finest LOD always, and D = 500, 750, 1000, 1500, 2000, 2500, 3000, 3500 m; level i (from 0) draws the first (8 − i) / 8 of the plants.

In the engine: a block with `Seed` −1 is the same each time; `CastShadows` does nothing yet.

## IDA references
| Rule | Function | Address |
|---|---|---|
| Rectangular: defaults, blueprint's size | constructor; `preSetup` | `0x1809b5a00`; `0x1809b5b30` |
| Rectangular: 1, and the sets of copies | | `0x1809b82d0` |
| Rectangular: 2, 3 | `UniformRandom`; `Random`; `AngularRandom` | `0x1809b8dc0`; `0x1809b95c0`; `0x1809b9c80` |
| Defaults | constructor | `0x1809cb630` |
| `Seed` −1 | `preSetup` | `0x1809cbf20` |
| 1, 5, 6 | builds the sets of copies | `0x1809d13d0` |
| 2–4 | makes the matrices | `0x1809d1e60` |
| Areas | on an edit | `0x1809d0be0`, `0x1811078d0` |
| Terrain height | `cTerrainManager::vf23` | `0x180920960`, `0x1809df340` |
| `Offset` | `iAssetBlock::cOffsetElement` | `0x1808de8f0` |
| Detail | distances; choice; copies | `0x1808fe140`; `0x1809011b0`; `0x1808ff300` |
| Thinning distances | table | `0x1812683b0` |
