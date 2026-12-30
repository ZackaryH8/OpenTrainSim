# Irregular asset blocks (areas of trees and grass)

Status: draft, from the files only. The blueprint is `Editor\Irregular asset block.xml`
(`cIrregularAssetBlockBlueprint`). It has no model: the placed `cDynamicEntity` carries a
`cIrregularAssetBlockComponent` that outlines an area to be filled when the tile is loaded.

| Field | Meaning |
|---|---|
| `Point` | corners as `x y z 1`, from the object's `cPosOri` position along its axes |
| `Triangulation` | `u32` indices into `Point`, from 0, three per triangle |
| `Area` | square metres, the sum of the triangles seen from above |
| `Density` | 10000 to 6000000 seen; fits plants per km² (trees 20000-45000, grass millions) |
| `AssetBP`, `AssetBP2` | blueprint IDs of what grows |
| `Ratio` | 0.5 in every block seen |
| `ScaleVariance` | -0.5 to 0.6 |
| `RandomRotations`, `CastShadows`, `ThiningLods` | booleans |
| `Distribution` | only `Random` seen |
| `Seed` | `i32` |
| `Radius`, `Centre` | a bounding sphere |

UNKNOWN: the generator, and everything marked as assumed in QUESTIONS.md Q141.
