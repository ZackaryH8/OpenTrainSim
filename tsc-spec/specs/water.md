# Water surfaces

Status: draft
Evidence: the installed route tiles and blueprints; `Dev/Shaders/Water.fx`, `WaterCubeMap.fx` and `WaterFlat.fx`; static
reading of `GameManagerVC64.dll`; one screenshot of the game.

## Purpose
Rivers, lakes and the sea are flat rectangles that the route's builder lays over the ground. They have waves, mirror
the sky and hide the ground below. Rivers that are lofts (`WaterFlow.fx`) and models with `WaterScenery.fx` are not these.

## Inputs
| Input | Units | Range | Source |
|---|---|---|---|
| `Width`, `Length` | m | > 0; unset is the largest f32 | `cWaterComponent` of the placed `cDynamicEntity` |
| `Colour` | RGB, 0 to 1 | alpha is not used | the same |
| `MurkDepth` | m | 0 and up | the same |
| place and axes | m | | its `cPosOri` |
| `Reflections` | `eTrue` / `eFalse` | | `cWaterComponentBlueprint` in the `cWaterBlueprint` |
| `Colour`, `MurkDepth` | as above | | the same; only used when the placed one has no size |
| `DetailWater` | level | 0 to 5 | player profile, option 27 |
| `Dev/water.dds` | normals, up in green | 32 bit | wave picture |

## Outputs
| Output | Units | Range | Consumer |
|---|---|---|---|
| colour and depth of the surface | | | the picture; what is drawn later is hidden below it |

## Behaviour
Colours are 0 to 1 and are not converted from sRGB. `t` is seconds, `x` and `z` metres in the route.

1. The rectangle is centred on the object's place: half the width each way along the object's X, half the length along
   its Z. The `Scale` of its `cPosOri` does not count: the matrix the corners come from is without it. The object has no model.
2. A placed one without a width or length is 10 m by 10 m with the blueprint's colour and murk depth. Otherwise all of
   its own values hold. `Reflections` always comes from the blueprint.
3. The look goes by the level: 0 is `WaterFlat`; 1 is `WaterCubeMap` for all; 2 is `Water` for a surface that reflects and
   `WaterCubeMap` for one that does not; from 3 on it is `Water` for all. The level is option 27 as it is, 2 until it is read.
4. The mirror picture of `Water` is the scene mirrored at the surface, half as wide and high as the screen. At level 2 it
   holds the sky alone. Levels 3, 4 and 5 add scenery up to 250, 375 and 625 m away.
5. Waves (`Water`): the wave picture is read at `(x/9 + 0.2 t, z/9)` and at `(x/7, z/7 + 0.021 t)`. The two, each 0 to 1,
   are added, 1 is taken away and the result is made one long: the normal `n`. `WaterCubeMap` has 13 in place of 7.
6. `Water`: `d` is how much farther ahead the ground behind the pixel is than the surface, less 0.2 m, at least 0.
   - `n` goes from straight up to the waves by `0.1 + 0.1 d`, at most 1.
   - Mirror share `f = 0.3 + 0.7 (1 - |e·n|)²`, with `e` the way from the camera.
   - The mirror picture is read at the pixel, moved by `-0.05 (n.x, n.z)`, less with distance and not at all from 1000 m.
   - Murk `m = d / MurkDepth`, at most 1; with a `MurkDepth` of 0 it is 1 everywhere.
   - Below: from what is behind (moved a little by the waves) to `Colour` × global light colour, by `m`.
   - Highlight `h` = sun colour × `2 f max(0, r·l)^128`, `r` the mirrored view and `l` the way to the sun.
   - Colour `0.75 (below (1 - f) + mirror f) + h`, blended over the scene by `min(3 d, 1)`: the soft shore.
7. `WaterCubeMap`: `f = 0.3 + 0.4 (1 - |e·n|)⁵`; colour `0.9 × global light colour × (behind (1 - f) + cube map f) + h`, with
   exponent 64. It covers the scene fully. The cube map is `Dev/cubemap.dds`.
8. None of the shaders has fog.
9. The depth is written after the colour.

## Timing
Each frame, after the solid scene and its lighting.

## Edge cases
- Colour 0 and murk 0: nothing of the ground shows, and the water is the sky alone, darker near by.
- Some tiles have two surfaces that overlap at almost the same height.

## IDA references
Base 0x180000000. Read from a disassembly; the functions are not yet named in the IDB.

| Rule | Function | Address | What is there |
|---|---|---|---|
| 1 | corners | 0x1809E8B50 | half sizes along the axes of `cPosOri::vf24_o40` (0x1808FA7B0), which has no scale |
| 2 | `cWaterComponent` from its blueprint | 0x180995920, 0x180995AB0 | width +0xC8, length +0xCC, reflections +0xD0, colour +0xD4, murk +0xE4 |
| 1, 2 | hands the surface over | 0x1809960E0 | to `cWaterRenderer` slot 10 (0x180931E60) |
| 3 | level from option 0x1B | 0x180931E20 | into +0xE4; 2 at the start (0x18092FFA0) |
| 3 | choice of shader | 0x180933B70 | |
| 4 | mirror picture | 0x180933F20, 0x180934D36 | size 0x180932FAB |
| 9 | draw | 0x180931269 | |

## Open questions
- Q147: the profile of the player who made the screenshot has `DetailWater` 1, but the picture looks like level 2.
