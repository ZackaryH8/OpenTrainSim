# 3D models (`.GeoPcDx`)

Status: draft
Evidence: all 4,093 installed files parsed and load in full (1,713 of them after unscrambling, see
Edge cases), several drawn by the engine. Rules marked IDA are from the code.
Container: [../serz.md](../serz.md). Made by the shipped `ConvertToGEO` from `.IGS`.

## Structure
Root `cHcGeometry`:

| Field | Content |
|---|---|
| `LODController` | list `LOD` of switch distances |
| `Material` | list of materials |
| `SourceLToPTransform` | local-to-parent 4×4 matrix per transform (16 f32) |
| `TransformDependency` | parent index per transform, −1 = none |
| `TransformName` | name per transform; animations and scripts address nodes by it |
| `Root` | scene graph |
| `VertexData` | vertex and index buffers |
| `RootMinExtents`, `RootMaxExtents` | bounding box |
| `NamedObject`, `CollisionRoot`, `OcclusionRegion…` | usually empty or nil |

The three transform lists run in parallel. Transform names may carry a detail
prefix (`1_1000_name`). Matrices are for row vectors, with the translation last.

## Space
Metres; X right, Y up, Z forward: left-handed. Seen from the front, triangle corners run
anticlockwise, and the original culls clockwise ones. Confirmed by drawing the Class 166: lettering
reads correctly, the right-hand doors are at +X and the cab is at +Z. Of all triangles, 98%
agree with their normals this way.

## Scene graph
Nested nodes through `Child`:

| Node | Effect |
|---|---|
| `cHcSGBoundingSphere` | centre, radius, transform; culls its children |
| `cHcSGNodeLODSelector` | distance detail, see below |
| `cHcSGNodeMaterial` | applies a material (reference) to its children |
| `cHcSGNodeZSorter` | sorts children by `SortPoint` (transparency) |
| `cHcSGNodeBlendTransforms` | transform list for skinned meshes, see below |
| `cHcGeometryNode`, `cHcGeometryNodeSameState` | draws primitive sets with one transform |

**LOD selector** (IDA). With n distances in its controller:
1. Of the first n children only one is drawn: the first whose limit is at least `z · k`. Past the last
   limit none is. `z` is the depth of `Point` along the view direction, not its distance (a flag for the
   distance exists, but nothing sets it). `k = f · fov / 75°`, with the horizontal field of view, zoom
   included, and `f` by the option `DetailViewDistance` (26): 0 → 1.33, 1 → 1.1, 2 → 0.85, 3 → 0.6. The option
   `DetailObjectLOD` (29) is only stored in the scenery manager (+0x90) and has no reader.
2. Children after the first n are always drawn. Attached parts (doors, bogie detail) sit there,
   usually with a selector of their own, so they do not depend on the parent's range.

**Skinned meshes.** Each entry of `TransformID` is a node (`blendBone_…`, a child of its bone) whose matrix to the
model takes the vertices from the mesh's own space to the model. That space can have another unit: many drivers are
in centimetres, with a scale of about 0.01 in these matrices only. At rest all matrices in a list are the same (all 613
skinned models of one install; 349 of them are not the identity).

*Static* (IDA): `cHcGeometryNodeSameStateSkinned::Draw` (0x18076d7b0) sets each palette entry to the listed node's current
matrix, with no inverse bind matrix, and blends in the fixed-function pipeline.

The skin shaders do the same (shipped source, `dev/Shaders/SkinDiffuse.fx`): a palette of 32 matrices, and position and
normal are the sums of up to four of them times `BLENDWEIGHT`. `BLENDINDICES` are places in the `TransformID` list, stored
as four floats; unused slots have weight 0.

`PrimaryTransformID` is left out when it is 0 (IDA). `TransformID` can be −1 for none.

A **primitive set** gives type (triangle list or strip), primitive count, first
index, vertex base and vertex range. A strip of n triangles uses n + 2 indices; there is no restart
index, and strips are joined with empty triangles. The set does not name its vertex buffer: it is
the one whose vertex type is the same object as the material's `VertexType`.

## Buffers
- Vertex buffer: `NumVertices`, a vertex type, and a blob. Blob size = count ×
  stride (299 of 299).
- Index buffer: `NumIndices`, `BytesPerIndex` (always 2), blob of u16.
- A vertex type is either a list of elements in order, or one `FVF` number using
  the public Direct3D 9 flexible-vertex-format bits.

| Element type | Bytes |
|---|---|
| FLOAT2 / FLOAT3 / FLOAT4 | 8 / 12 / 16 |
| D3DCOLOR | 4 |

Usages seen: position, normal, texture coordinate 0–2, tangent, colour, blend
weight, blend index. Common strides are 24, 28, 32, 40, 52 and 64 bytes. FVF
values seen: 274 (32 bytes), 266 (32), 66 (16), 594 (44). 266 formally means three blend weights, which
the engine reads as the normal (inferred, only used by unlit materials).

## Materials

| Class | Use |
|---|---|
| `cHcEffectMaterialDx` | named `.fx` shader, with named float and 4-float parameters |
| `cHcExplicitStateMaterial` | older fixed shader with diffuse/ambient/emissive/specular |
| `cHcAnimatedMaterial` | as above plus scrolling UVs (speed U, V) or texture frames (frames per second) |

Shared fields: textures by name, vertex type, address mode, filters and LOD bias
per texture stage, alpha mode (none, blend, add, subtract), alpha test and
reference (always 127), two-sided or back-face culling, Z write and test. Fields at their
default are left out: `BackFaceCulled` false, `TwoSided` false, `ZWriteEnabled` true, `Visible` true
(inferred from which values occur).

Blending for `cHcExplicitStateMaterial` (IDA), where a is the source alpha:

| Mode | Result |
|---|---|
| BLEND | source · a + target · (1 − a) |
| ADD | source · a + target |
| SUBTRACT | target − source · a |

Every `cHcEffectMaterialDx` has mode none; its shader sets its own blending (shaders.md).

### Animated materials
Time is in seconds. It advances by the real time of each frame, kept between 0.01 and 0.1 s, and
stops while the engine's clock is paused (IDA).

- `UVController`, list of `UVChannel`, `SpeedU`, `SpeedV`: the offset fract(time · speed) is added to the texture
  coordinates of that channel. Only the `…UVOffset` shaders use it.
- `TextureAnimator`, list of `StageIndex`, `FrameRate`, `Frame` (texture names without the bracketed number): the
  texture of that stage is frame number floor(time · rate) mod count.

Texture names look like `..\textures\[00]name`: a path relative to the model's folder, ignoring
case, to a [.TgPcDx](tgpcdx.md). The bracketed number is not part of the file name.

## Edge cases
- 1,713 files, all in add-on packs (`RSC/ECMLS`, `RSC/UKLEDsignals01`, `DTG/Class375Pack01` and
  others), have scrambled vertex and index blobs. The key is in the pack's `_.sbn`; see
  [pack-encryption](pack-encryption.md).
- `LightGlowFadeDistance` and `CustomMaxVisibleDistance` often hold meaningless
  numbers (e.g. 10³⁴). Ignore implausible values.
- 4-vectors occur both as inline arrays and as nested `cHcRVector4` objects.

## Open questions
- Meaning of the bracketed texture number (`[00]` and `[08]` are common; others up to 84 occur).
- Meaning of the detail prefix.

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| LOD selector | `cHcSGNodeLODSelector::Draw` | `0x180769b80` | one of the first n children, then all the rest |
| LOD selector 1 | `cHcGeometry::vf2` | `0x18075D1F0` | sets `k` for a model, context +0x148 |
| LOD selector 1 | `cGraphicsEngine::SetViewDistance` | `0x180908010` | option 26 to +0x210; far plane 4 km, 10 km at 3 |
| LOD selector 1 | `cHcGeometryLODController::PickLevel` | `0x180762760` | distance to level, −1 past the end |
| Blending | `cHcExplicitStateMaterial::ApplyState` | `0x180772710` | render states per alpha mode |
| Blending | `cHcEffectMaterialDx::ApplyState` | `0x180775c80` | the same for effects |
| Animation | `cHcAnimatedMaterial::Update` | `0x180775280` | offsets and frame number |
| Animation | `cHcEngine::AdvanceClock` | `0x18078f6d0` | the time it uses |
| Animation | `cHcShaderTechniqueDx::ApplyPass` | `0x18078d2b0` | which texture stages get the offset |
