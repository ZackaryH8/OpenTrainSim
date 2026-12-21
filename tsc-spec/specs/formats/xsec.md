# Cross-sections (`.XSec`)

Status: draft
Evidence: 265 files parsed. Container: [../serz.md](../serz.md)

## Purpose
A 2D outline swept along a ribbon to make track, road, platforms, walls and wires.

## Structure
`cHcCrossSections` → `CrossSection` list. Each `cHcCrossSection`:

| Field | Type | Seen | Meaning |
|---|---|---|---|
| `Name` | string | | section name |
| `Shader` | string | `LoftTexDiff.fx`, `LoftTexDiffTrans.fx`, … | shader |
| `VStride` | f32 | 0–150 | length along the sweep per texture repeat (m, inferred) |
| `LOD` | u32 | 0–2 | detail level |
| `VisibleDistance` | f32 | 20–5000 | draw distance (m, inferred) |
| `CastsShadows` | bool | | optional |
| `Texture` | 4 strings | | one per stage; `[00]` alone = unused |
| `Segment` | list | | outline pieces |

Each segment is one strip: `Point0`, `Point1` (position), `Normal0`, `Normal1`, and
texture coordinates `U0`, `U1`. Points are 4-vectors: across, up, ~0, 0.

## Behaviour
1. Each segment becomes a ribbon of quads between its two points.
2. Texture u comes from the segment; v = distance along the sweep / `VStride`.

Both rules are inferred from the data, not yet observed in game.

## Open questions
- `VStride` = 0. How curves are subdivided. Which side is positive.

## Related text file
`dev/crossSections.txt` is an older text version: per section a name, a texture
name, the stride, a segment count, then pairs of (across, up, u) points. It also
shows metres and a stride of 5.333.
