# Shader and sky-library files

Status: draft (file types; looks of the most used shaders)

| Extension | Format | Origin |
|---|---|---|
| `.fx`, `.fxh` | Direct3D effect source, text | game (`dev/Shaders`), sky library |
| `.fx.o` | compiled Direct3D 9 effect | game |
| `.shaders` | XML list of named shaders | game: `dev/StandardShaders.shaders` is loaded at start-up (below); `dev/Shaders/*.shaders` are older copies (`standard.shaders` is PS2 only) |
| `.vsh` | compiled vertex shader | older tools |
| `.vcl`, `.vsm` | PlayStation 2 vector-unit source | leftovers, unused |
| `.hlsl`, `.glsl`, `.glsl15`, `.vert`, `.frag` | shader source text | sky library |
| `.cso` | compiled Direct3D shader (`DXBC`) | sky library |
| `.cso.vars` | binary list of shader variable positions | sky library |
| `.spv` | SPIR-V | sky library |
| `.dat` (under `data/SilverLining/Clouds`) | cloud voxel models | sky library |
| `.wrl`, `.in` | VRML model, small text tables for clouds | sky library |

The sky library is SilverLining, a commercial third-party product in
`data/SilverLining`. Its files are private to it and are not specified; a
reimplementation needs its own sky.

Shaders are copyrighted code. Do not copy them. What matters is the **names** that
models refer to ([geopcdx.md](geopcdx.md), [xsec.md](xsec.md)), since each name
implies a look, a set of textures and a vertex layout.

## Looks
From the shipped effect sources and the deferred lighting pass. All arithmetic is on stored colour values,
with no sRGB conversion.

- **Lit:** colour · (ambient + sun · max(0, N·L)). Where the lights come from, and the two extra ones without
  deferred lighting: [environment.md](../environment.md).
- **Highlight:** power · max(0, N·H)^exponent · min(1, 16 · N·L) · sun, if the exponent is above 0.
  Power is `SPECULARPOWER`, exponent is `CUSTOMPARAM0`.
- **Reflection:** strength · surroundings cube map in the mirrored direction.
- **Light map:** the ambient part alone is multiplied by the light map's red channel; the sun's part is not.

| Shader | Look | Textures | Vertex needs |
|---|---|---|---|
| `TrainBasicObjectDiffuse.fx` | lit | diffuse | normal, UV 0 |
| `TrainBumpSpecEnvMask.fx` | lit + highlight + reflection (0.3), the last two scaled by diffuse alpha | diffuse, normal map, cube map | normal, tangent, UV 0, UV 1 for the normal map |
| `TrainSpecEnvMask.fx` | as above without normal map; reflection 0.2 | diffuse, cube map | normal, UV 0 |
| `TrainGlass.fx` | lit + highlight, mixed with the reflection by f = 0.3 + 0.4 · (1 − \|V·N\|)^5; alpha goes from the texture's to 1 by f. Alpha blended, no Z write, one-sided | diffuse, cube map | normal, UV 0 |
| `TrainDecal.fx` | texture, alpha blended over the solid surface before it is lit. It only changes the colour, not the surface's normal or its unlit flag, so on an unlit surface it is unlit too (text on a backlit cab screen stays bright in a dark cab) | diffuse | UV 0 |
| `Lit3DirSingle` | lit | diffuse | normal, UV 0 |
| `UnlitSingle` | texture as it is | diffuse | UV 0 |
| `TrainLightMapWithDiffuse.fx` | lit, with light map | diffuse, light map | normal, UV 0, UV 1 for the light map |
| `TrainUprightViewFacingFlora.fx`, `TrainViewFacingFlora.fx` | the same shader twice. Always faces the camera: all corners of a quad share one position, and UV 1 is added to x and y in view space; lit with an upward normal | diffuse | UV 0, UV 1 |
| `TrainFlora.fx` | lit with an upward normal, shape as modelled | diffuse | UV 0 |
| `PrelitViewSpaceOffset` | texture · vertex colour; corners placed as for flora. Glows of lamps | diffuse | colour, UV 0, UV 1 |
| `PrelitPerpAxisViewSpaceOffset` | as above, but turns only around the normal n: corners move by UV 1 x along normalize(n × p), p = position from the camera | diffuse | normal, colour, UV 0, UV 1 |
| `…UVOffset` (older shaders) | as without the ending, with moving texture coordinates ([geopcdx.md](geopcdx.md), Animated materials) | diffuse | as without the ending |
| `TrainGlassWeatherEffects.fx` | lit, alpha blended, no Z write, no reflection; raindrops bend what is behind and lower the alpha ([windscreen-rain](../windscreen-rain.md)) | diffuse, raindrop normals | normal, UV 0 |
| `StencilShadow.fx`, `TrainShadowOnly.fx` | not visible; shapes for casting shadows | | |

Relatives of `TrainBumpSpecEnvMask.fx`. "· a" means scaled by diffuse alpha. `TrainBump…` has a normal map
on UV 1, the others have none.

| Shader | Highlight | Reflection |
|---|---|---|
| `TrainBumpSpec.fx` | yes | – |
| `TrainBumpSpecMask.fx` | · a | – |
| `TrainBumpSpecEnv.fx` | · a | 0.3 |
| `TrainBumpEnv.fx` / `TrainBumpEnvMask.fx` | – | 0.5 / 0.5 · a |
| `TrainSpecEnv.fx` | yes | 0.2 |
| `TrainEnv.fx` / `TrainEnvMask.fx` | – | 0.2 / 0.2 · a, and no ambient light |

## Palettes (people's clothes)
`SkinDiffusePallete2.fx`, `SkinNormalPallete2.fx` and `TrainBasicObjectDiffusePallete2.fx` (spelled so) have no
colour texture. Texture 0 is a mask: red and green are the shares of the two palettes, blue is ignored, alpha is the
lightness l. Textures 1 and 2 are the palettes, often the same one; `SkinNormalPallete2.fx` has a normal map as
texture 3, on UV 0. A palette's row is one set of colours, dark to light from left to right; some have more than
one ramp side by side. Drawn without the palettes, people are red and green.

1. Colour = (r · p₀ + g · p₁) / (r + g), lit as `SkinDiffuse.fx`; 0 where r + g = 0.
2. p = palette of width w and height h at u = lerp(0.5/w, 1 − 0.5/w, l), v = (index mod h)/h + 0.5/h.
3. The index (0–255) belongs to the copy: `Palette0Index` and `Palette1Index` of its render component, saved with a
   placed object. When the game makes the object it takes the blueprint's number, or for −1 a random one from 0 to 254.
   Only if the blueprint is `Palettised` (`eTrue`): else its numbers are ignored and the index is 0. A saved object keeps
   what was saved.
4. The effect says that it has palettes, and in which textures, by annotations of `RWRenderInfo` (`Palletised`,
   `Pallete0TextureIndex` to `Pallete2TextureIndex`); the u, v pairs go to its `PALLETE_DATA`.

Checked against a screenshot of the game: people placed along a route have the colours that
rules 2 and 3 give for their saved numbers. `TrainBumpSpecEnvPalette1.fx` has one palette, multiplied by the RGB of
texture 0, with the highlight's strength in the palette's alpha.

## Replacement of older shaders (IDA)
On loading, every `cHcExplicitStateMaterial` that is not under a `cHcSGNodeZSorter` gets an effect instead,
chosen by vertex format and not by its shader name. `cHcAnimatedMaterial` is left alone, wherever it is and whether
or not anything of it moves. One use under a sorter is enough for a material to keep its shader.

| FVF | Effect |
|---|---|
| 66 | `TrainBasicObjectVertexColoured.fx` |
| 266 | `TrainBasicObjectUnLit.fx`, or `TrainEmissiveUniformGlowUnLit.fx` if the emissive colour is not black |
| 274 | `TrainBasicObjectDiffuse.fx`, or `TrainEmissiveUniformGlow.fx` if the emissive colour is not black |
| 594 | `TrainViewFacingLegacyUnlit.fx` for `PrelitPerpAxisViewSpaceOffset`, otherwise `TrainViewFacingLegacy.fx` |
| other | `TrainBasicObjectDiffuse.fx` |

In the models that load, every blended older material is under a Z sorter, so only solid ones are replaced. The
engine goes by shader name instead; whether names and vertex formats always agree was not checked.

The cube map slot of a model names a texture called `dummy`; the game supplies the real one.

## Named fixed-function shaders (`dev/StandardShaders.shaders`, IDA)
The game reads this file when the display starts, from the install's `Dev` folder, and builds every
`Shader` whose `PlatformShader` has `Platform="PC"`. These definitions are what the older materials
that are **not** replaced (above) draw with. The file is game data, and the engine reads it
too (`assets::NamedShaders`) instead of guessing from the shader name.

The file is XML with entities for `,` `;` `|` and similar, and an `ext:` namespace prefix (on the schema's
attributes) that is never declared, so strict XML parsers reject it. 61 shaders. Per shader: `PlatformShader` (`VertexFormat`),
one or more `Technique`s (tried in order; `Requirements` text such as `TextureStages,2;`), each with
`RenderPass`es of `RenderStage`s (`UVChannel`, `TextureIndex`, optional `TextureTransformFlags`) holding
`D3DTextureStageVars` (`ColorOp`, `ColorArg1`, `ColorArg2`, `AlphaOp`, `AlphaArg1`, `AlphaArg2` as Direct3D 9
numbers: `D3DTOP_*`, `D3DTA_*`). Also `VertexShader` names (10) and `Lights` (19).

Example, `PrelitDualLightmap`: stage 0 selects texture 0 (UV 0); stage 1 multiplies by texture 1 (UV 1),
alpha from texture 1.

How the game turns a technique into states (IDA, confirmed):
- A stage **with** `D3DTextureStageVars` sets every attribute that the file's own schema lists for that
  element, each to the state number in its `ext:textureStageStatePC` (1 `COLOROP`, 2 `COLORARG1`, 3
  `COLORARG2`, 4 `ALPHAOP`, 5 `ALPHAARG1`, 6 `ALPHAARG2`, 24 `TEXTURETRANSFORMFLAGS`), from the schema's
  `default` where the element leaves it out: `MODULATE(DIFFUSE, TEXTURE)` for colour and alpha, flags 0.
- A stage **without** it gets a fixed set: `MODULATE(TEXTURE, CURRENT)` for colour and alpha, flags 0.
- `TextureIndex` picks the material's texture (schema default 0; negative for none).
- `UVChannel` sets `TEXCOORDINDEX`: a number is that vertex set; `NORMAL` and `REFLECTION` (any case) are
  camera-space normal (0x10000) and reflection vector (0x30000), and these also force
  `TEXTURETRANSFORMFLAGS` to `COUNT2` (2).
- For such a stage `ApplyPass` also sets the stage's texture matrix (data 0x181633F20), overriding any animated material's:
  **u = 0.5·x + 0.5, v = 0.5·y + 0.5**, with x, y of the camera-space vector (x right, y up; v not flipped; the reading
  as u, v follows standard Direct3D 9 rules). No scroll.
- A `RenderPass`'s `AlphaOp` gives blend factors: NONE one/zero, ADD source alpha/one, BLEND source alpha/
  one minus source alpha, MODULATE zero/source colour, MULALPHA zero/source alpha, ADDDESTINATION
  destination alpha/one. MODULATE2X, in the schema, is not in the list. Three shaders have a second pass,
  all ADD: `PrelitDualAdd`, `PrelitDualAddReflectmap`, `Lit3DirDualUVOffsetAdditivemap`. (This counts first techniques;
  fallback techniques have later passes with BLEND and MODULATE2X, the latter leaving its factors unset.)
- **First pass** (`cHcExplicitStateMaterial::ApplyState`): if the material has an alpha mode, its blend is used, and the
  pass's factors must be NONE or the same (else error "First pass alpha mode conflict", blend unset). If it has none, the
  pass's factors apply (NONE: opaque). Five single-pass stencil shaders, e.g. `PrelitDualStencilmap`, say `BLEND`.
  Later passes enable blending with their own factors.
- `Lights` entries: POINT, SPOT, anything else directional. A technique with lights is lit by them
  (`D3DTA_DIFFUSE` is the lit colour); without, the vertex colour is the light (prelit).
- `VertexShader="X"` loads `Dev/Shaders/X.vsh`.

The ops the file uses are 2, 4, 5, 7, 12, 13, 16 and 18 (`SELECTARG1`, `MODULATE`, `MODULATE2X`, `ADD`,
`BLENDDIFFUSEALPHA`, `BLENDTEXTUREALPHA`, `BLENDCURRENTALPHA`, `MODULATEALPHA_ADDCOLOR`); arguments
`DIFFUSE`, `CURRENT`, `TEXTURE`, and `TEXTURE` or `CURRENT` with `ALPHAREPLICATE`. Some shaders use UV sets
2 and 3. The first technique of every shader needs at most 4 texture stages or vertex shader 1.1.

## Open questions
- Which shipped models keep a named shader (blended, under a Z sorter), and which names they use.
- How a `Technique`'s `Requirements` is checked.
- The same for the other shaders. Most used by models: `SkinDiffuse.fx` (173 materials),
  `TrainEmissiveGlow.fx` (96), `TrainPostDPPObjectDiffuse.fx` (96), `LoftTexDiff.fx` (80).
- What the emissive colour adds to older materials that are not replaced.
- How the glow of the `…Glow` shaders is drawn.

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| Palettes 2 | `cHcEffectMaterialDx::vf18` | `0x180777ec0` | u, v from the index and the texture's size; the size and half texels are set at `0x18076499f` |
| Palettes 2 | `cHcEffectMaterialDx::vf13` | `0x180775ba0` | sets `PALLETE_DATA` from the three indices |
| Palettes 3 | `cSceneryRender::preSetup`, `vf1_o8` | `0x1808e4d00`, `0x1808e5290` | only if `Palettised`; −1: random mod 255 |
| Palettes 4 | `cHcEffectMaterialDx::vf19` | `0x180779665` | texture indices at +0x5F0 to +0x5F2 |
| Replacement | `cHcGeometry::ReplaceLegacyMaterials` | `0x180760a90` | choice by vertex format |
| Replacement | `cHcGeometry::IsMaterialUnderZSorter` | `0x180762070` | which materials keep their shader |
| Named shaders | `LoadNamedShaderFile` | `0x180785dd0` | reads `<root><dir>\<name>.shaders`, keeps `Platform="PC"` |
| Named shaders | `InitDisplayAndShaders` | `0x18078f3c0` | display start; calls the above with `Dev`, `StandardShaders` |
| Named shaders | `cHcShaderTechniqueDx::cHcShaderTechniqueDx` | `0x18078dd70` | builds a technique: passes, stages, states, lights |
| Named shaders | `cHcShaderTechniqueDx::ApplyPass`, `cHcExplicitStateMaterial::ApplyState` | `0x18078d2b0`, `0x180772710` | texture matrix, pass blending |
| Named shaders | (data) | `0x181633e40` | the 7 states of a stage without `D3DTextureStageVars` |
| Named shaders | (data) | `0x181634600` | pass `AlphaOp` names and their blend factors |
