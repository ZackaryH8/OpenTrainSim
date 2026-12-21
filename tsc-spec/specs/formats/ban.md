# Animations (`.ban`)

Status: draft
Evidence: all 564 loose files decode to the last byte; all 164,659 rotation keys
are valid quaternions. Made by the shipped `IAOptimiser` from `.ia`.

## Purpose
Keyframes for named nodes of a [model](geopcdx.md): levers, doors, wheels,
semaphores, people. Not a SERZ file. All little-endian.

## Layout, in order

**Header**

| Field | Type | Notes |
|---|---|---|
| unknown | f32 | always 0.4 |
| unknown | u32 | always 0 |
| clip name | 64 bytes | zero-terminated; bytes after the zero are garbage |
| duration | f32 | seconds |
| node count | u32 | n |
| unknown | u32 | always 0 |
| unknown | u32 | always 1 |

**n node records**

| Field | Type | Notes |
|---|---|---|
| node name | 32 bytes | zero-terminated; matches a model transform name |
| translation keys | u32 | T |
| rotation keys | u32 | R |
| unknown | 2 × f32 | always 0 |
| translation step | 3 × f32 | x, y, z |
| translation base | 3 × f32 | x, y, z |
| unknown | 4 bytes | nearly always 0 |

**Key data**, per node in the same order: T translation keys of 4 bytes, then R
rotation keys of 6 bytes, then padding to a multiple of 4 (contents garbage).

## Translation key
A u32: x is the top 11 bits (`raw >> 21`), y the middle 11, z the low 10.
`position = base + step · raw`, per axis (metres). A step of 0 means constant. (IDA-confirmed;
the first version of this spec had the split backwards.)

## Rotation key
Three u16 words a, b, c:

- `x = ((a & 0x7fff) − 16384) / 16384`
- `y = ((b & 0x7fff) − 16384) / 16384`
- `z = (c − 32768) / 32768`
- `w = √(1 − x² − y² − z²)`, 0 if the root is negative; negated if the top bit of a is set.
- The top bit of b means the key is stored negated (used by the blend below).

## Version
The version float after the magic is 0.2, 0.3 or 0.4, picking `cAnimation0/1/2`. All shipped
files are 0.4 (`cAnimation2`). The node record has a flag at record offset 72: bit 0 = the node
is mirrored (scale −1).

## Timing and sampling
1. Keys are evenly spaced at **30 per second**.
2. `frame = time · 30`; `key = ⌊frame⌋`; `t = frame − key`. If `1 − t < 0.001` use `key + 1`, t = 0.
3. Hold the key when `t < 0.001` or `key > count − 2`.
4. The result is the inverse of the turn it stands for: use `(−x, −y, −z, w)`. (Found on the Class 156 speedometer: read as it is, the needle runs 0→100 anticlockwise and ends in the wrong place. Not yet confirmed in IDA, which of the matrix build or the key encoding does the inversion.)
5. Translation: linear. Rotation: `q0·(1−t)` (negated if key 0 is flagged) `+ q1·t`, normalised.

## Use (engine)
The sampled translation and rotation replace the node's local ones; scale is ±1 by the mirror
flag. Translations are absolute in the parent's space. See `../animation.md` for what drives time.

## Open questions
None.

## IDA references
`LoadAnimationFile` 0x181138630 (version dispatch), `cAnimation2` vf0/vf1, `cAnimation2::SampleTranslation`
0x1811414f0, `cAnimation2::SampleRotation` 0x181141360.
