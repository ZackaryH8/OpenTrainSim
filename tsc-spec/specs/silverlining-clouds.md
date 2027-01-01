# SilverLining: clouds and their shadows

Status: draft (read in IDA; cloud count, sizes and drift checked by running the game's own code, 2027-01-01; nothing compared with a picture)
Related: [silverlining](silverlining.md) (layers the game makes, rain, fog), [silverlining-sky](silverlining-sky.md) (light colours), [environment](environment.md).
Evidence and labels: as in silverlining-sky.md. Numbers in `code` are config keys with the shipped value.

## What the shipped weathers use
CONFIRMED (game data). All layers are infinite and `RelativeToCameraAltitude`; no weather has growth, transitions or rays.
| Weather | Layers: type, height, thickness, density, alpha | Falls |
|---|---|---|
| `SL_Clear`, `SL_Foggy` | none | – |
| `SL_Cloudy` | cumulus congestus 2000, 100, 0.8, 0.7 (spin 0.1); cirrus 4000, 200, 1 | – |
| `SL_Overcast` | stratus 2000, 200, 0.9 | – |
| `SL_Raining` | stratus 1000, 200, 1 | rain 15 |
| `SL_Stormy` | stratus 2000, 200, 1 | rain 30 |
| `SL_Snowing` | stratus 1000, 200, 1 | dry snow 5 |

So stratus, congestus and cirrus are enough for the core game. Add-ons may use the rest.

## Layers
CONFIRMED.
- Infinite layers are squares round the camera, whatever width the file gives: cirrocumulus and cirrus 50000 m, stratus 200000, mediocris 20000, congestus 30000, cumulonimbus 4000, stratocumulus 30000.
  Clouds that drift out at one side come in at the other, except for cirrocumulus and cirrus, which stay still.
- A finite layer stands at its longitude and latitude with its own width and length.
- Opacity of a cloud = layer fade × `Alpha` × edge fade. Edge fade starts at 0.1 of the layer's size from its edge.
- Curvature: a finite piece at distance r from the middle (the camera, for infinite layers) is lowered by R − √(R² − r²), R the polar radius.
- Order: farthest first. Finite layers whose heights overlap go by the distance to their middles; otherwise by the smaller of the distances in height to base and top.
- Light is worked out again only when a relight is due (20 s) or the cloud is new, at most 1000 pieces a frame.
- Random numbers: x ← (1103515245 x + 12345) mod 2³¹, from 0; as a fraction x/(2³¹ − 1). The same clouds come every time. CHECKED (first values 5.7486·10⁻⁶, 0.655154).

**Drift** (CHECKED by moving a layer): silverlining.md "Cloud motion".

## Cumulus
Settings by type:
| | Mediocris | Congestus | Cumulonimbus |
|---|---|---|---|
| Piece (voxel) size, m | 80 | 300 | 400 |
| Droplet radius, m; number per cm³ | 5·10⁻⁶; 1200 | 4·10⁻⁶; 350 | 5·10⁻⁶; 300 |
| Albedo | 0.88 | 0.9 | 0.3 |
| Extinction, transition, vapour chance | 0.05, 0.001, 0.06 | 0.1, 0.001, 0.06 | 0.06, 0.0001, 0.06 |
| First vapour, first steps | 0.3, 10 | 0.3, 30 | 0.2, 4 |
| Distance factor | 0.8 | 0.57 | – |
| χ, α, ν, β | 0.984, 0.001, 0.8, −0.10 | 0.984, 0.001, 0.5, −0.10 | – |
| Sizes, step, m | 500–2000, 100 | 500–5000, 100 | – |
| Light reach, m | 1800 | 1800 | 1800 |
| Ambient factor, height gradient | 0.7, 0.05 | 0.8, 0.13 | 0.7, 0.2 |

The remaining keys are in `SilverLining.config` under the prefixes `cumulus-mediocris`, `cumulus-congestus`, `cumulonimbus`.

### Which clouds there are
CHECKED for `SL_Cloudy`: a model of these rules gives the 255 clouds of the game's code, each with its place and size, in still air and in wind (covering 0.92 of the square, biggest about 3800 m).
1. Plank's exponential law. Size D starts at max + step/2 and goes down a step at a time while D > min. Clouds in a band:
   n = ⌊2 · area · step · α³ · density / (π χ) · exp(−α D)⌋ (metres).
2. Width and depth are each D − step/2 + random · step; height = (mean/max)^β · ν · mean, mean being that of width and depth. All three must be above the piece size.
3. Place: up to 20 tries, even over the layer less half the cloud's size, height even in [base, base + thickness]. Refused if nearer another than r + r', r = half the wider side × distance factor. After 20 it is put there all the same.
4. If the share of the square covered (squares of the piece size) is below 0.95 · density, one more run adds clouds until the density is reached.

No `.WRL` or `.DAT` cloud files exist for mediocris and congestus, so these are always made this way.

### A cloud's pieces
CONFIRMED in code; grid sizes CHECKED (a 3700 m cloud is 12 × 6 × 12).
- Piece size = min(type's, width/4, depth/4). Counts = ⌊side/size⌋. Each piece's own size is ±20% (`cumulus-voxel-size-variation`), its place moved at random by up to half a size.
- Shape E = max(0, 1 − (x² + z²) − y²) with x, z from −1 to 1 and y from 0 to 1 upwards; the lowest row × 2 (congestus). Mediocris: y from −1 to 1, no doubling.
- Start: vapour where random · E > 1 − first vapour; active seeds at the four quarter points of the bottom (congestus) or in the middle (mediocris).
- Step, in place, one piece after another:
  active' = (not active and vapour and a neighbour 1 or 2 away on an axis is active) or random < E · transition;
  vapour' = (vapour and not active) or random < E · vapour chance;
  cloud' = (cloud or active) and random > (1 − E) · extinction.
  Congestus does not look up, mediocris not two up.
- CHECKED: after the 30 steps a large congestus has pieces in about half the bottom row and 0.27, 0.23, 0.22, 0.05, 0.03 of the rows above.
- Without `EnableGrowth` the cloud stays as it is from then on.
- Wind lean, congestus only: each row is moved by wind · height / updraught, centred; updraught = max(15 m/s, wind · height/width). Towards +sin(direction) in x (east) and −cos(direction) in z (north),
  the way rain goes and not the way the layer drifts.
- Order of the random draws (CHECKED). For each cloud: width, depth, one that is not used. For each cell: three whole numbers from 0 to size/2 − 1, its shift, to one side only (up only for congestus), and one for the first vapour.
  Each step, for each cell: three, one more if it is cloud then, and two more (turn, ±20% size) the first time it becomes cloud. Then the cloud's place: x, height, z, for each try.
- The cloud's own size, used for the place and the shading, is measured again from the shifted cells: their spread + 4 · 1.4142 · size. Mediocris has two cells more than its counts.

### Light and colour of a piece
CONFIRMED in code.
- Depth τ = π r² · N·10⁶ · size; opacity 1 − e^−τ (about 0.995 for congestus).
- Light = light colour · (1 − clamp01(l/reach)) · τ · albedo/(4π), l the way from the piece towards the light inside an ellipsoid round the cloud.
- Colour = (light · p + ambient · ambient factor) · (0.9 + 0.1 h), p = 0.75(1 + cos²) of the angle between view and light, h a fraction made from the piece's place. Kept to 0.85 at most without changing the hue.
- Whole cloud darker with density: × (1 − 0.10 density³).
- Brighter upwards: × (1 + n·gradient), n = −1 at the bottom of the board to 1 at the top.
- Fog towards the sky's colour behind the cloud: f = exp(−min(1, density·distance)²), density = 1/20000 m · exp(−height/8435); alpha goes down with it.
- Near fade: alpha falls with the square of the distance within one piece's size.

### Drawing
- Each piece is a board facing the camera, 2·√2 · size wide, 0.8 as high (cumulonimbus 1), turning at the layer's spin, half of them backwards.
- Picture 32 × 32: 1 − (22/9) r² + (17/9) r⁴ − (4/9) r⁶ from the middle (r = 1 at the edge) in colour and alpha. Blend: one / inverse source alpha.
- Sorted far to near in each cloud; sorted anew when the view of it has turned 5°, one cloud a frame.

## Cumulonimbus
CONFIRMED in code; no shipped weather has one.
- One cloud fills the layer. From a random file of `Clouds/cumulonimbus/vrml` (`cn01`, `cn02`: spheres with place and radius), drawn with the 16 pictures of `CloudAtlas.tga`; if none loads, by the steps above in
  an anvil shape (anvil from half the height, neck 0.2).
- Virga boards (`virga.tga`, alpha 0.3) hang below the lowest pieces.
- Lightning starts by itself at a random time within 100 s of the last, lasts 0.5 s: brightness 1 − t/500, glow clamp01(cos(0.1t)/e^(0.005t) + 0.5), t in ms. Bolt from the cloud to the ground in steps of up to 50 m,
  turned by up to 50°, with branches (chance up to 0.08, 0.3–0.5 as thick). Pieces near it are lit by 5·10⁴/distance².
- It gives no thunder to the game (no reader found) and no overcast.

## Stratus
CONFIRMED in code.
- Two sheets, base and top, 200000 m square, 128 × 128 squares (768 with density under 1), curved with the earth. Picture `stratus.tga`, repeating every 20000 m, turned into heights t → h:
  c = density^0.6; density under 1: h = (max(0, t − (1 − c))/c)^0.8 (`stratus-cloud-bulgy-exponent`). Density 1: h = t^0.8, and when thicker than 300 m (thickness − 300 + 300 h)/thickness.
  So the shipped decks are uneven at density 1 too, and thin where the picture is dark.
- Seen from above with the camera at the top or higher, from below at the base or lower.
- Shader `Stratiform`: multiple scattering between base and top with the phase tables of the DLL (1801 directions, three colours, `0x1813AA4C0` and two more for the first set, `0x1813B4DB0` and on for the second).
  Extinction 0.5, tint 1.1, sky light = ambient × 0.8, ground light = ambient × fog, edge falloff 3. Alpha = fade × `Alpha`.
- Inside it the library reports fog: density 0.001 with ramps of 300 m at base and top, colour 0.8 × the sun's brightness.
- Overcast: silverlining.md.

## Cirrus and cirrocumulus
CONFIRMED in code.
- One curved sheet of 10 × 10 squares with `cirrus.tga` or `cirrus2.tga` (at random), or `cirrocumulus.tga`. An even fade to the edge is off, as the layer is not one that wraps.
- Colour = light on clouds × 1.0 + ambient × 0.1. Fog: towards the sky's colour behind it by 1 − exp(−distance · density).
- Plain source alpha blending; fog density 10⁻⁵, inside it too. No shadow.

## Stratocumulus
CONFIRMED in code and `Stratocumulus.fx`; no shipped weather has one.
- Grid of 250 m cells. Clouds are made as for cumulus with density × 3, up to 10 more runs; each adds its shape to the cells' chances (vapour 0.1, transition 0.001, extinction 0.1). 20 steps, empty top rows cut off.
- 3-D picture with two channels: cloud or not, and 1 − 0.1 · random.
- The shader goes through the box in 100 steps. Opacity of a step 1 − e^(−extinction·step), × 1.05, stop at 0.95. Extinction = π r² N·10⁶ with r = 6·10⁻⁶ m, N = 500.
  Light = light colour² · const · second channel · g, g = Henyey–Greenstein with 0.875, kept to 1–10; const = extinction · 0.95 · 100/(4π).
  Ambient = sky 0.15 and multiple scattering 0.2, rising to × 1.7 at the top. Edges moved by a noise picture (2500 m pattern, 1100 m), growing with distance as 1 − e^(−2t). Exposure 1.2, gamma 2.2. Steps are jittered by ±20% near the camera.

## Shadows on the ground (`TerrainShadows`)
CONFIRMED in code and `dev/Shaders/DeferredDirectional.fx`. On in `SL_Cloudy` and `SL_Overcast`.
1. Once a frame the library draws its clouds, seen from the sun, into a 1024² white picture (`shadow-map-texture-size`), fitted to the camera's view up to 10000 m. They are black, with their usual opacity.
   Cirrus is left out. With the sine s of the sun's height below 0.1 (`shadow-sun-height-cutoff`) the black is mixed with white: colour 1 − s/0.1. (`shadow-map-darkness` belongs to an older system and is not read.)
2. The game's deferred sun pass multiplies the sun's shadow factor by max(picture at the point's place, e), e = clamp01(2 |2uv − 1| − 1): full shadow in the middle of the picture, none at its edge.
   Only the sun's part of the light is taken; the ambient stays.
3. Off when the weather's `TerrainShadows` is `eFalse`.

## Open
- No picture of the game has been compared; the light on pieces and the stratus shader are only read.
- The stratus shader's own mathematics is in `Shaders/Stratiform*` as shipped and is not repeated here.

## IDA references
All `SilverLining::` unless given.
| Function | Address | There |
|---|---|---|
| `CloudLayerFactory::Create` | `0x18107ba40` | class of each type number |
| `CloudLayer::vf42`, `vf46`, `vf62` | `0x181076980`, `0x181077ef0`, see class | drawing and relight, edge fade, curvature |
| `CloudLayerCompare::IsFarther` | `0x1810d5430` | order |
| `CumulusCloudLayer::vf16`, `LoadConfig`, `AddGeneratedCloud` | `0x1810e6900`, `0x1810e4ae0`, `0x1810e36b0` | making the clouds |
| `CloudGeneratorExponential::vf2` | `0x1810fe880` | sizes and numbers |
| `CloudDistributorRandomFast::vf2` | `0x181100630` | places |
| `CumulusCloud::vf26` | `0x1810dccd0` | grid |
| `CumulusCongestusCloud::vf31`, `vf27`; `CumulusMediocrisCloud` the same | `0x1810ede30`, `0x1810ed720`; `0x1810e77f0`, `0x1810e70c0` | start, step |
| `CumulusCloud::ComputeVoxelLight`, `ApplyWindShear`, `DrawInternal` | `0x1810e17b0`, `0x1810e1b90`, `0x1810db510` | |
| `Metaball::ComputeColor`, `PhaseFunction::Evaluate` | `0x1810f4500`, `0x1810aa6e0` | colour |
| `CumulonimbusCloudLayer::vf16`, `CumulonimbusCloud::GetShapeProbability`, `CumulusCloud::LoadVrml` | `0x1810b1480`, `0x1810f0160`, `0x1810df2f0` | |
| `Lightning::Build`, `BuildBranch`, `GetBranchProbability` | `0x1810fd4b0`, `0x1810fd8c0`, `0x1810fcca0` | |
| `StratusCloudLayer::vf65`, `vf41`, `vf50`; `StratusCloud::vf26` | `0x1810afab0`, `0x1810b04d0`, `0x1810b0cd0`; `0x1810ec750` | heights, fog, overcast, mesh; draw `0x1810eaf30` |
| `ThreadContext::BuildMiePhaseTable` | `0x181080050` | phase tables |
| `CirrusCloudLayer::vf16`, `vf41` | `0x1810af350`, `0x1810aef80` | light `0x1810e7e30` |
| `StratocumulusCloudLayer::GrowStep`, `CreateVolumeTexture` | `0x1810bc080`, `0x1810bea00` | |
| `Atmosphere::GetShadowMap`, `ShadowMap::Begin`, `ComputeBounds` | `0x18106e1b0`, `0x1810a3e00`, `0x1810a4070` | |
| `cLightManager::cDirectionalLight::DrawDeferred` | `0x180953970` | game's use of the shadow picture (weather controller slots 31 and 32) |
