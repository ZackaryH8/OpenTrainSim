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

## Curve subdivision
The network builder samples a ribbon so that no chord is more than **0.007 m** from the curve
(constant at 0x1816582AC, passed by `Network::cNetworkBuilder::GetRibbonLoftOrRenderSections`
0x180A502B0 to `cNetworkRibbon_SamplePoints` 0x180B1AD40; `cCurveArc::getNumPointsAdaptive`
0x18070F650 uses it as the sagitta limit).

## Junctions
Track junctions are not plain sweeps. `Network::cNetworkBuilder::buildJunction` (0x1809D53D0) picks a
builder per pattern (`cDressedJunction…`), sized by the track section blueprint's
`JunctionProperties` (`CheckRailIndent`, `GuardRailLength` 1.5, `GuardRailExtLength` 0.25,
`GuardRailExtOffset` 0.1, `RailWidth` 0.07, `SleeperPitch` 0.65, `SleeperHeight` 0.12,
`SleeperGaugeExt` 0.45, `SleeperWidth` 0.15, `SleeperMaxLength` 4.5, sleeper texture and its u, v
range; values from `oxfo_padd_track02o`). Rails come from `createRailsFromProfiles` (0x180A658F0),
are clipped by `createClipLinesFromRails` (0x180A65CD0), and timbers are laid by
`Network::cNetworkBuilder::createSleepers` (0x180A61A80), square to the junction's axis, reaching to
the outermost rails. The three-way builder is 0x180A45390.

The section blueprint's `CrossSectionCapID` cross-section holds ballast without sleepers and one rail
of `RailWidth` centred on 0: the junction parts (inferred from the data; the read of it has not been
found in the code). The plain section's sleepers are painted on its ballast strip.

Not specified: where each builder starts and ends, and the blades' shape (their timing: `../track.md` "Junctions").

## Open questions
- `VStride` = 0. Which side is positive.

## Related text file
`dev/crossSections.txt` is an older text version: per section a name, a texture
name, the stride, a segment count, then pairs of (across, up, u) points. It also
shows metres and a stride of 5.333.
