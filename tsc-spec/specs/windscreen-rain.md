# Rain on the windows

Status: reviewed (static)
Related Lua API: [GetWiperPairCount](lua-api/GetWiperPairCount.md), [GetWiperValue](lua-api/GetWiperValue.md), [SetWiperValue](lua-api/SetWiperValue.md)
Evidence: `cWeatherGlassRenderer` in IDA (Update 0x18096a620, Render 0x18096ace0, grids 0x18096d740, drops 0x18096dec0, name to pane
0x18096bd10, container 0x18096bc30, boost 0x18096bfd0); `cControlContainer` (Update 0x180bab940, SetLocation 0x180baa680);
`cRefractiveEffectRenderer::Render` 0x18090c250; the game's loose shaders (`WGEDensityGrid.fx` for the water,
`TrainGlassWeatherEffects.fx` for the glass); wiper pairs, masks and normals of installed vehicles. No capture.

## Purpose
In rain, drops land on a vehicle's windows, join, run down and bend the view through them. Wipers clear them.

## Inputs
| Input | Units | Range | Source |
|---|---|---|---|
| precipitation density and type | - | 0–1 | [environment](environment.md) |
| `GlassWeatherEffectBoost` | - | 0–1 | `cWeatherTypeEntry`, blended and weighted as the rest of the weather |
| `WiperPairs` | - | up to 8 used | `cControlContainerBlueprint` |
| wind, velocity of the vehicle | m/s | | weather; `cRailVehicle::GetVelocity` |

`cWiperPair`: `SlaveToAnimationA`, `SlaveToAnimationB`, `TextureID` (the mask), `NormalsTextureID`. Any of them may be empty.

## Behaviour
1. **Glass.** A visible material whose name begins with `weatherglass_` (any case) shows pane N − 1, N being the number after it, read as
   C does (`0x` hexadecimal, `0b` binary, a leading 0 octal, else decimal). Panes are 0 to 7. Its textures do not matter.
2. **Whose water.** The panes belong to the vehicle whose cab or passenger view the camera last entered, and stay its own while the camera
   is outside. Entering another one empties every pane. Both views of a vehicle share the panes. Axes are those of the cab's interior, or
   of the carriage's in the passenger view.
3. **Density** on glass is the precipitation density times 1 for rain, 0.4 for sleet, 0.6 for hail and 0.1 for snow.
4. **Blades.** Each update the container stores the time of each blade's animation over its length, if it has that animation.
   `SetWiperValue` changes only the stored value.
5. **Grid.** Each pane is 512 × 512 cells over UV 0. A cell holds a mass and a speed, −1, 0 or 1 cells a step each way. Cells where the
   normals texture has less than full alpha are a frame and stay empty.
6. **Drops.** Up to density 0.0001 none land. Else a pane adds up the time t since any last landed, and min(512, t × density × 512 × 9.1)
   is the limit of a random count from 0 to one less. Boost × 512 is added; the sum is held within 0 to 512. Each lands on a random cell
   with a mass of 12 to 199 255ths. Above 175 it leaves half there and a quarter in each of the 4 cells beside.
   All panes share one picture of what lands, and each takes only its own last drops out of it, so they also get each other's.
7. **Shelter** is tested at the camera: inside a volume that blocks the weather no drops land. Rule 11 still uses the density outside.
8. **Force** on a mass: gravity (9.81) plus 0.4 of the air, which is 0.1 of the wind less the vehicle's velocity. Only the part along the
   glass counts. Water is also drawn to wetter cells beside it (4) and pushed a random way (0.3).
9. **Moving.** A cell at rest starts once the push is over 6, and a moving one stops under 1.5. 95 % of its water goes along and the rest
   stays behind as the trail.
10. **Wiping**, only with a mask. It has a time t of 16 bits for each blade (animation.md, "Wiper mask texture"); the blade passes a cell at
    (65535 − t) / 65534. Each step empties the cells between the blade's last place and its present one. There is no test for an
    animation that started again: such a jump wipes all in between. A mask without alpha reads as 1 there, so its blade B wipes near rest.
11. **At the blade.** Cells within 0.001 of its place gain min(0.07, 0.1 × density) × a random share × how far it went, for each of
    the 8 cells beside them that it passes.
12. **Drying.** Each step adds (1 − density) × time × 0.001 to a sum that every cell then loses. Once it has reached 0.0005 it starts
    again from 0 in the next step.
13. **Surface.** Height is 3 × mass, and 0.2 more where there is any. Its slope to the cells beside is the normal.
14. **Look.** The glass shows what is behind it, moved by tilt × |tilt| × 0.3 of the screen's width, across mirrored. A tilt under 0.004
    is none. The glass's own texture fades with the tilt. The sun's colour counts twice; fog and point lamps do not reach it.
15. **Order.** The glass is drawn after everything sorted, precipitation and headlight flares, from one copy of the picture taken before
    all glass. Each pane is opaque and shows that copy, so where panes overlap only the last one drawn is seen. Smoke comes later.

## Timing
A step is due once 0.03 s have gone by, at most one in a frame, and at once on entering a vehicle. It uses all the time since the last.
Only in Deferred Mode; otherwise the glass stays dry.

## Edge cases
- Pairs of passenger views have no mask and no animations: their glass gets wet and is never wiped.
- About a quarter of the installed masks are DXT compressed, which blurs the low byte of t.
- Glass with no valid number, or one above the number of panes the vehicle has, gets no texture (`cHcEffectMaterialDx::ApplyState`
  0x180775c80). Direct3D 9 reads that as black (known of Direct3D, not seen in the game): its own texture goes away and the view is
  bent as far as it goes.

## Open questions
- None that block the engine. Not compared with a capture.
