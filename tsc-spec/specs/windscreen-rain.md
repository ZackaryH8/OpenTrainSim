# Rain on the windscreen

Status: draft (static)
Related Lua API: [GetWiperPairCount](lua-api/GetWiperPairCount.md), [GetWiperValue](lua-api/GetWiperValue.md), [SetWiperValue](lua-api/SetWiperValue.md)
Evidence: the game's loose shaders (`TrainGlassWeatherEffects.fx` for the glass, `WGEDensityGrid.fx` for the water), read for what
they do; the developer guide ("Window Particles"); wiper pairs, masks, normals and cab models of the installed vehicles. No capture.

## Purpose
In rain, drops land on the cab's windows, join, run down and bend the view through them. Wipers clear them.

## Inputs
| Input | Units | Range | Source |
|---|---|---|---|
| precipitation density | - | 0–1 | [environment](environment.md) |
| `WiperPairs` | - | 0 to 4 pairs | `cControlContainerBlueprint` |
| position of each blade | - | 0–1 | rule 2 |
| external force (airflow) | - | - | set by the program; not traced |

`cWiperPair`: `SlaveToAnimationA`, `SlaveToAnimationB`, `TextureID` (the mask), `NormalsTextureID`. Any of them may be empty.

## Behaviour
1. **Glass.** Glass that gets wet has a material of `TrainGlassWeatherEffects.fx`, named `weatherglass_N`. N counts the vehicle's wiper
   pairs from 1 (also written `01`). Most of these materials also name the pair's normals and mask among their textures. In at least one
   vehicle the number and the textures disagree; which one the game follows is open.
2. **Blades.** `SlaveToAnimationA` and `B` are `AnimationID`s of the vehicle's `AnimSet`. A blade's position is the time of that animation
   over its length. Both blades of a pair often have the same animation.
3. **Water** lives in a square grid laid over the glass's UV 0 (U to the right and V down, seen from inside). Drops have a fixed size in
   that grid, so they look too large on a texture with much unused space, and flattened where the texture is stretched. Water is only
   where the normals texture has full alpha; anything less is a frame between two panes.
4. **Force.** The normals texture has the glass's normals in the vehicle's axes. The part of gravity along the glass pushes the water,
   and with it 0.4 of the external force.
5. **Drops.** New drops land at random places. About 95 % of the water in a cell moves on with a drop and the rest stays behind as its
   trail. Water is drawn to wetter cells beside it and gets a random push to the side (0.3).
6. **Holding on.** A drop at rest starts to move once the force on it (mass × 9.81) is over 6; one that moves goes on until it is under 1.5.
7. **Wiping.** The mask has a time t of 16 bits for each blade (animation.md, "Wiper mask texture"). The blade passes a texel at the
   position (65535 − t) / 65534; 65535 is never. In each step all texels are emptied whose position lies between the least and the
   greatest the blade had since the last step. If its animation has started again in between, that is both ends and not the middle.
8. **At the blade** some water gathers beside the place last wiped, more in denser rain, at most 0.07 of a full drop.
9. **Drying.** Water goes away slowly once the rain stops.
10. **Look.** The slope of the water between neighbouring cells gives a normal, steeper at the edge of a drop. The glass shows the picture
    of all that is behind it, shifted by the square of that normal (its sign kept) times 0.3 of the screen, corrected for the screen's
    shape and held within the picture. Very small normals count as none. Where there are drops the glass's own texture fades. The
    shader's low quality has no drops.

## Timing
Not traced: the step of the simulation and the size of the grid are set by the program.

## Edge cases
- Views from passenger seats have pairs without mask and animations: their glass gets wet and is never wiped.
- About a quarter of the installed masks are DXT compressed, which blurs the low byte of t. A few have no alpha, so no blade B.

## Open questions
- How the program chooses the glass of a pair (Q165), the simulation's numbers (Q161), how it tells that an animation started
  again (Q162), the first index of `GetWiperValue` (Q163), and what snow and hail do on the glass (Q164).
