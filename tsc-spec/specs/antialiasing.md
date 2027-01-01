# Antialiasing

Status: draft (static: IDA, the installed shaders and their compiled `.fx.o`; no capture)
Related Lua API: none
Evidence: `GameManagerVC64.dll`; `dev/Shaders/IntermediateToBB.fx`, `PostProcessFXAA.fx`, `FXAA3_11.fxh`;
`data/scaleform/ScreenFrontEndSettingsMenu.swf`; `Languages/en.lan`

## Purpose
How the game smooths edges: one setting, `Antialiasing` in the player profile, picks a level.

## Levels
Read as a number from 0 up. The menu lists 0 to 9; 10 and 11 are in the table but not in the menu.

| Level | Menu | MSAA type | Scene width x height | FXAA |
|---|---|---|---|---|
| 0 | Off | 0 | 1x1 | no |
| 1 | FXAA | 0 | 1x1 | yes |
| 2 | FXAA + 4 x MSAA | 4 | 1x1 | yes |
| 3 | FXAA + 8 x MSAA | 8 | 1x1 | yes |
| 4, 5, 6 | FXAA + 1x2, 2x1, 2x2 SSAA | 0 | 1x2, 2x1, 2x2 | yes |
| 7, 8, 9 | FXAA + 2x3, 3x2, 3x3 SSAA | 0 | 2x3, 3x2, 3x3 | yes |
| 10, 11 | - | 0 | 2x4, 4x2 | yes |

## Behaviour
1. **Deferred Mode (TSX) is needed for FXAA and SSAA.** Without it, or if its buffers cannot be used, FXAA is switched off
   and there is no larger scene buffer, so only MSAA is left.
2. **MSAA** is a property of the back buffer only. The device is created with the level's type if the card supports it for
   both colour and depth, otherwise with none. In Deferred Mode the solid scene is drawn to the G-buffer, whose depth
   surface is created without multisampling, so MSAA cannot smooth it; it only reaches what the forward stage draws
   straight to the back buffer. So with TSX on, levels 2 and 3 are little more than FXAA.
3. **Supersampling** makes the G-buffer that many times wider and higher than the screen. Without it, the picture is copied
   to the back buffer before the forward stage; with it, after the forward stage, which then also draws at the larger size.
4. **Shrinking** averages 8 point samples of the large picture, all with weight 1, whatever the scale. In screen pixels from
   the pixel's centre: ±(0.6300, 0.4447), ±(0.3210, 0.4598), ±(0.1236, −0.0060), ±(0.3804, 0.3618). They come from
   (±½, ±½), (0, ±0.4) and (±0.4, 0) turned by −18°, where the shader uses the already turned x to turn y (so it is not a
   true rotation). The weight is 2 − distance², held within 0 to 1.
5. **FXAA** is NVIDIA's FXAA 3.11, quality preset 39, with subpixel 0.75, edge threshold 0.125, least threshold 0.0312, and
   brightness 0.299 R + 0.587 G + 0.114 B. It runs at screen size, after shrinking. It is the first of the effects of the
   last full-screen stage (stage 5, priority 1000), after all forward drawing (stage 4).
6. **`-MLAA`** on the command line, at any level above 0, uses `MLAA.fx` in place of FXAA.
7. Cut-out materials (alpha test) keep or drop whole pixels: no alpha to coverage was found.
8. Smoke and the other particles, then the HUD, are drawn onto the picture after FXAA (render stage 6, particles.md rule 17), so neither is smoothed.

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| Levels | `gAntialiasingLevels` | 0x181268570 | 24 bytes each: type as text, a number nobody was seen to read, width and height factors (+12, +16) |
| 1, 3, 6 | `cGraphicsEngine::vf7` | 0x180903E80 | Reads the level (+596), sets scene size (+576, +580), supersampled (+624), FXAA (+625), MLAA (+626) |
| 2 | `cHcDisplayManager::init` | 0x1807801E0 | `mMultiSampleType`, support check, device creation |
| 2 | `cGBuffer::CreateResources` | — | Depth surface with multisampling 0 |
| 3 | `cGraphicsEngine::vf14`, `vf15` | 0x180906490, 0x180906720 | Copy at the start or at the end of the forward stage |
| 4 | `cGBuffer::CopyIntermediateToBackBuffer` | 0x1809F53D0 | Picks `IntermediatetoBB` or `IntermediatetoBBSS`; pixel size is the screen's |
| 5 | `cGraphicsEngine::CreatePostEffects` | 0x18090AC20 | The effects in order |
| 5 | `cGraphicsEngine::cFinalFSEffectRenderer::vf1` | 0x18090C2A0 | Runs the effects of the last stage |

## Open questions
- Rules 2 and 7 are not checked against the running game.
