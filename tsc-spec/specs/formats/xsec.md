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

**Sides.** The `LoftTexDiff`, `LoftTexDiffTrans` and `LoftTexDiffAlpha` shaders set no culling (`CullMode = None` in
`dev/Shaders/*.fx`), so a strip shows from both sides. From `Point0` to `Point1`, the front is on the right-hand side:
a strip going from right to left (across falling) faces up. Flat fences (`SP202D/Lofts/Walls`) have
an outline for each side, `…_Right_Plane` and `…_Left_Plane`, in exactly the same place.

**Holes.** The loft shaders with `Trans` in their name, and `LoftPostDPPTexDiffSpec`, test the alpha of the texture
(greater than 127; read in `dev/Shaders/*.fx`). None of them sets a blend state. Those with
`Alpha` in their name blend by it instead (source alpha), without a test. The rest do neither. `LoftPostDPPTexDiffSpec` is for thin things such as wires: the overhead line of Hamburg - Hannover
(`HH_Catenary01`) is a flat panel 1 m high with the messenger wire and droppers painted on it.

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
the outermost rails (in junctions `Network::cNetworkBuilder::createClippedSuperSleepers` 0x180A62DD0,
through `laySleepersBetweenClips` 0x180A66B20). The three-way builder is 0x180A45390.

**Timber texture** (`initSleeperVertices` 0x180A66760, `loftSleeper` 0x180A67480): with h the half gauge
above, e = `SleeperGaugeExt`, S = h + e (half a plain sleeper) and Δu = `SleeperMaxU` − `SleeperMinU`, a
timber of length L is lofted across the line as up to four rungs, each spanning `SleeperWidth` either side
of its middle line, v = `SleeperMinV`…`SleeperMaxV`:
- at its start, u = MinU, and at its end, u = MaxU;
- with d = min(2e, L/2), when L − d > 2.2·h, two more rungs: at d from the start, u = MinU + (e/S)·Δu, and at
  d from the end, u = MaxU − (e/S)·Δu.

So a long timber keeps the plain sleeper's texture scale over its two ends (overhang and outer rail's chair)
and only the middle is stretched; a timber no longer than about a plain sleeper is one quad, stretched.
The pass that sets flag `dword_181658024` to 2 lays the same timbers without the middle rungs (a second mesh,
use unknown).

**Junction cross-section** (`Network::cDressedJunction::findJunctionCrossSection` 0x180A5D3E0): the
section's render blueprint `CrossSectionCapID`; if that is empty, the `CrossSectionID` with `cap` after it;
if the cross-section library has neither, `Kuju\RailSimulator\RailNetwork\Track\oxfo_padd_track01cap`.
(An add-on track whose cap is not installed, such as the ATS ones of King's Lynn without the ATS pack's
caps, gets the stock Paddington one.) It holds ballast without sleepers (outline `Ballast`) and one rail
(outline `Rail`) centred on 0, about `RailWidth` wide but not exactly (the ATS rails reach ±75 mm for 70 mm); a rail-only track's cap has no ballast. Each junction piece is lofted with the outlines of one
name (`Network::cNetworkJunctionBuilder::loftJunctionPiece` 0x180A36800, which sets the outline name and
calls `SectionBuilder_LoftSections`). The cross-section library (`cCrossSectionLibrary::vf6` 0x1808178C0) loads a
cross-section by name on first use and puts the folder of its own name in front of its texture names, so the
fallback's textures are the Paddington ones. Inside a junction's window the plain section is taken not to be drawn at all (assumed, not found in the code).
The plain section's sleepers are painted on its ballast strip.

`cDressedJunction::initBlockFromSection` (0x180A5CBE0) sets the half gauge used for every rail:
h = (gauge + `RailWidth`) / 2, the gauge being `TrackGauge` of the ribbon's `cTrackRulesBlueprint` (offset +100 of
its `iTrackRulesBlueprint` part, the second argument), 1.435 m when that is not between 0.001 and 10. Installed loose
track rules give 1.435, except the three "Loft Rules" files (100, so 1.435). `RailWidth` is junction properties +16.
r1 = h - `CheckRailIndent`.

**Turnout geometry (IDA, confirmed).** The turnout builder (`cNetworkJunctionBuilder::createTurnoutJunction`
0x180A3CFA0) takes the rail profile polylines of the main-out and turn-out ribbons (52-byte vertices: a
base position plus an offset vector that a lateral distance scales) and finds where their rails first cross
(`findProfileCrossing` 0x180A38DA0: first segment crossing in X/Z, answered as the distance along each
polyline). It keeps a window either side of that point on both ribbons for the dressed junction object
(`cDressedJunctionTurnout`, vf1 0x180A6C320, which calls `buildGeometry` 0x180A33BC0).

`buildTurnoutRails` (0x180A3DB40) then builds the rails of the junction as separate pieces, not as the
ribbons' own rails with notches. It finds the crossing of the two stock rails
(`findProfileCrossing` again, via 0x180A37A10) and four crossings of rail edges, one for each pair of
inner rails (`findRailEdgeCrossing` 0x180A38040, rail offset plus or minus half the `RailWidth`). Each
crossing gives up to six pieces, each made by `addRailPiece` (0x180A36DF0): a stretch of one ribbon's
profile whose lateral offset moves linearly from a start value to an end value, so a rail can bend from
its own place on one line to the other line's (wing, closure and nose pieces; some with a forced height).
A flags word in the section's junction properties (dword 30 of the parameter block, bits 0x1 to 0x400 and
beyond) switches each piece on. `0x180A50D40` gives the length of the crossing zone: from the first
crossing (at least 0) to the second, or 5 m past the first if there is none.

Junction property fields (floats at the object): `CheckRailIndent` +0, `GuardRailLength` +4,
`GuardRailExtLength` +8, `GuardRailExtOffset` +0xC, `RailWidth` +0x10, `SleeperPitch` +0x14,
`SleeperHeight` +0x18, `SleeperGaugeExt` +0x1C, `SleeperMaxLength` +0x24; the flags are at +0x2C.

Turnout pieces as built (`buildTurnoutRails`; `A` is the branch profile, `B` the main, σ = +1 when the
branch leaves to the right, `h` the rail centre offset, `w` the rail width, `r1 = h - CheckRailIndent`):
- zone `[z0, z1]` along A: z0 where B at σw/2 meets A at σw/4 (0.5 if none), z1 where B at σw meets A at -σw
  (at least z0+1; z0+5 if none). The blades are A at -σh and B at +σh over `[z0, z1]`, hinged at z1.
- closure rails: B at σh from z1 to the crossing of the edges A at -σ(r1+w/2) and B at σ(h-w/2) (right-hand
  case); A at -σh from z1 to the crossing of A's edge at -σh+σw/2 and B's edge at σr1+σw/2.
- stock inner rails start at the wall plane (the vertical plane along the bisector) through the crossing
  of the edges A at -σ(h-w/2) and B at σ(h-w/2); outer rails are whole.
- check rails: a straight piece either side of the vee for `GuardRailLength` each way, flared at each end over
  `GuardRailExtLength`, opening by `GuardRailExtOffset`. Start about 0.05 m before the edge crossing.
- Pieces are built by `addRailPiece(profile, d0, d1, lateral, lateralDelta, ...)`; the piece flags word
  (dword 30 of the parameter block) is -1 and the length limits (dwords 15-22) are unlimited when no render
  rules object is found. ASSUMPTION(Q101): the routes carry none.

Planes (`sub_180A37A10` wrapper of the segment intersection 0x180A38620; confirmed): for two offset profiles
the bisector `b` of their directions at the crossing `P` gives two planes. `endB` is always the plane square to
`b` through `P`; the other (`v271`, the "start" plane) is the vertical wall along `b` through `P` when the
flag argument is 0 (normal `(b.z, b.y, -b.x)`), and the same plane as `endB` when it is 1. `addRailPiece`
passes the start and end planes (each with an enable byte) to the lofter (`RSLofter::cLofter::doLoft`
0x180A30260, clipper 0x180A6AF70), which keeps triangles where `n·p < d`; a piece may carry negated planes
(`n, d` all negated) to keep the other side. The block's piece length limits (dwords 15-22) are all 1e8 and
the flags word is all ones unless a render rules object says otherwise.

Crossing (`0x180A41FC0`, entered from 0x180A33390): 40 pieces; its four profile crossings are
(A at -h, B at +h) and (A at +h, B at -h) with the wall flag 0, the acute corners far either side of the middle,
and (A at -h, B at -h), (A at +h, B at +h) with flag 1, the obtuse corners just either side of it. The first
eight pieces are the four rails, each as a head and a tail piece, clipped by these planes. The other 32 are
wing and check rails whose distance ranges come from block dwords 9 to 14 (set by the crossing builder
0x180A3B030, not decoded) and the crossing's rail width `w`: ranges end `2w` before or `w` after the
crossings. Check rails are only start-clipped. Crossing parameter block (`createCrossingJunction` 0x180A40E70, then `cDressedJunctionCrossing`): dwords 0 to 4 and
15 to 29 as for turnouts. With D the distance along B at +h between its crossings with A at -h and A at +h
(each found by `findProfileCrossing`): dword 12 = `sqrt(max(0, D² - 4h²))`, dword 13 = `D/2`, dword 14 =
`(h - r1) / (2h)`; dwords 5 to 11 stay zero, and the crossing's `vf1` stores 1.0 or 0 in dword 11. The pattern's
vtable slot at +264 returns the pointer at pattern+0x28 (a render rules object, set through slot +256; the saved
patterns carry only a `State`, so none is known to exist). If it exists, its dwords 0 to 2 replace block
dwords 2 to 4 (guard length, flare length, flare offset), its dwords 3 to 10 the eight piece limits (15 to 22),
and its dword 11 the flags word. Where it is set is not found; no setter is reached from the junction builders.
Dwords 5 to 10 are not zero: `cDressedJunctionCrossing::buildGeometry` (0x180A33390) sets them just before the rails
are built, from the two meetings C1 (main line at -h, crossing line at +h) and C3 (+h, +h) measured along the
profiles: dword 6 is the smaller of the two main-line distances and dword 5 is that less the guard length; if C3 is no
later than C1 on the main line, dword 9 = dword 12 and dword 10 = 0, else dword 9 = 0 and dword 10 = dword 12;
dword 8 is the crossing-line distance of C1 less dword 9 (dword 7 is dword 8 less the guard length). The
profile half-length is rounded up to a whole metre (`sub_180A5C850` takes a value and rounds it up to a step of
1.0 m).

The crossing line is oriented so that its distance from C1 to C3 is positive (the builder swaps its in and out
halves otherwise). Lateral offsets are to the right of a profile's own direction (the wall plane's normal is the
right-hand normal of the bisector).

The rails (confirmed by running the builder's logic on symbolic block values; the 40 pieces):
- Every `addRailPiece` call of this builder ends with `last = 0`, so `RSLofter::cLofter::doLoft` clips only by the
  start plane (keeping `n·p < d`); the end plane is never read.
- Pieces 1 to 8 are the four running rails, each twice: rail A at -h is kept past the wall of C1 and past the square
  plane of C2 (A at -h, B at -h); B at +h before C1 and past C3; A at +h before C3 and before the wall of C4; B at -h
  before C2 and past C4. Each rail therefore loses the stretch between its two meetings.
- Pieces 9 to 40 are wing and check rails. Each is one profile at a lateral offset (+-h, or +-r1 = h minus the
  check rail indent) from distance `d0` to `d1` (expressions of dwords 5 to 10, 13 and 14, h, the guard length and
  the flare), optionally ramping the offset by +-flare offset over its length, and cut by the plane of one of 12
  further meetings (the check rail lines against the running rails). The table is in
  `world/src/junction/crossing.rs` (`MEETINGS`, `RUNNING`, `ROWS`); the interpreter that produced it is
  `tools/junction-rows/`.
- Patterns have no rules object in memory (see below), so every piece is built with unlimited length.

Live check: `tools/memread/patterns.py` reads the running game's memory for every pattern object (found by its
vtable) and prints the rules pointer at +0x28. On Great Western Mainline (Oxford to Radley, 957 patterns: 929
turnouts, 23 crossings, 3 double slips, 1 single slip, 1 3-way) it is null in every one.

### 3-way (decoded)

`cDressedJunction3Way::buildGeometry` (0x180A33E80) takes ribbon 0 = straight (`a3`), 1 = left turnout
(`profile`), 2 = right turnout (`a2`); `build3WayJunction` (0x180A45390) sets the block, `build3WayRails`
(0x180A46350) makes 40 pieces (16 of them a line's own running rail) and 13 crossings, all as
`addRailPiece` calls like the plain turnout. Block: dword 3 = half the flare length, 4 = half the flare
offset, 5 = half the guard length, 9/10 = distances along left turnout / straight at cross(left, +h; straight, -h),
11/12 = along right turnout / straight at cross(right, -h; straight, +h), 13/14 = along left / right at
cross(left, +h; right, -h) (h is half gauge). Junction length = `determineMinSectionLength` (0x180A5C850,
rounds up to a whole metre) of max(P, Q): with L = h + 1.25·SleeperGaugeExt, P = larger distance of
cross(right, -L; straight, +L) (else the shorter profile), Q = max(larger distance of cross(left, +L; straight, -L)
(else the shorter profile), 2·guard + max(dwords 9..12)). The pieces are in
`tsc-engine/crates/world/src/junction/threeway.rows`, generated by `tools/junction-rows/gen.py`.
Pieces 37 to 40 are the four switch blades (see "Switch blades"), not guards: the straight line's left and
right rail, the right turnout's left rail and the left turnout's right rail, each over
[max(z0, z1 - 8 m), z1], where the zone [z0, z1] is found for each turnout against the straight line as for a plain
turnout (`findBladeZone` 0x180A50D40).

### Distances to crossings (confirmed)

`findProfileCrossing` (0x180A38DA0) and `findProfileCrossingWithPlanes` (0x180A37A10) return distances summed along
the *offset* polylines, so on the inside of a bend they are shorter than along the centre line (0.4% at 0.75 m
offset on a 190 m curve, some 16 cm over 40 m). `findRailEdgeCrossing` (0x180A38040, used by the plain turnout for its closure
and check rails) returns distances along the centre line. `addRailPiece` reads all of them as centre-line distances
(start clamped to 0, end to the profile's length). Neither profile finder touches its two distance results when there is no
crossing. The last argument of `findProfileCrossingWithPlanes` is the direction: 1 looks along the first profile from its
start, 0 from its end (and along the second from its end), which gives the last crossing; the distances are then
the centre-line length less the offset length from the crossing to the end. Only the double slip uses 0, for the
second place where the inner rails of its two through ribbons cross (`findThroughToThroughCrossings`
0x180A52040).

### Switch blades (confirmed in the code, not compared with the running game)

Every junction kind lays its blades as `addRailPiece` pieces over a zone, then marks the mesh as moving:
- **Hinge:** straight, about the rail's place at the heel (the end of the zone away from the points' toe).
  `addBladeEntry` (0x180940860) registers it with an angle for each of up to four states of the pattern
  (`setBladeStateAngle` 0x1809408E0). The angle is 0 or ±`RailWidth` / (blade length), so an open tip stands one
  rail width (0.07 m) off, always towards the middle of the blade's own line.
- **Movement:** a state change sets the target angle of the new state (`setBladeTargetAngles` 0x180942870) and a
  constant turning speed of (range of the angles) / (seconds of the move) (`setBladeTurnSpeed` 0x180942920).
- **Taper:** over the whole length the outline narrows evenly to one line at the tip: across = f·x + (1 - f)·c, f from
  0 at the tip to 1 at the heel, c = ((a + 1)·max + (1 - a)·min) / 2 of the outline's own extent.
  a has the size 1 - 2·gap/`RailWidth` and points towards the middle of the blade's line, where gap is the distance
  between the centre lines of the two lines that part, at the tip (`calcBladeLean` 0x180A5D9A0; 0.5 if either line
  is too short). Plain turnouts always use 0.5. In a slip, the blades of a diagonal and of the through ribbon
  that parts from it share one a.
- **3-way taper** (`calc3WayBladeLeans` 0x180A5C0B0): the straight line's blades use the rule above against the turnout on
  their side. With z the tips and w the rail width: the turnout that parts first has a from its gap to the other turnout
  at its own tip. The one that parts last has a = 1 - 2(v - gap)/w towards its middle, gap to the straight line,
  v = ((1 - t)·a_first + t + 1)·w/2, a_first the size of the straight line's a beside the first turnout, and
  t = min(1, (z_last - z_first) / (heel_first - z_first)). It is 1 if a line is too short.

Which states a blade is open in (a state is the pattern's own number):
| Junction | Blade | Open in |
|---|---|---|
| Turnout | either | the state that leads to the other line |
| 3-way (0 straight, 1 left, 2 right) | straight, left rail | 1 |
| | straight, right rail | 2 |
| | right turnout, left rail | 0, 1 |
| | left turnout, right rail | 0, 2 |
| Slips | diagonals (inner ribbons) | 0 (first slipping state) |
| | through ribbons | 1 |

A slip's blades have no angle for states 2 and 3 (main and crossing line), so the original shows all of them
closed there, whatever the route through the slip.

### Slips (decoded)

Both slips use the same `addRailPiece` calls and the same sub-builders: the running
rails of each profile (0x180A52590 to 0x180A54E70), the blades (0x180A55560 to 0x180A56A80) and the check rails (0x180A57000
to 0x180A59120), gated by conditions on crossing distances. The tables are
`junction/doubleslip.rows` and `singleslip.rows`, written by `tools/junction-rows/gen.py`; they have a row for each way
through the builder's branches, so only some of the rows are laid in one junction.

The builders keep their crossings in globals that both slips share. Each first clears every "found" flag
(`resetSlipCrossings` 0x180A50EA0), and no piece of either slip reads a crossing that its own builder has not looked for,
so what was built before does not matter. (Only the *distances* are not cleared: a piece that reads one of a
crossing that was looked for and not found gets the last junction's.)

Blades of a slip: the diagonals' inner ribbons have one each, at the outer node. The through ribbons have one at each end, but only
where the slip is long enough: the zones of the two ends overlap those of the diagonals' crossing
(`(z1 + drawn outer) >= max(1.5·X_far - 0.5·X_near - drawn outer, 0) + drawn outer + 1`), or the through ribbon's rail meets the other
diagonal's beyond the heel, or it is clear of the wall there by 1.5 rail widths (`isClearOfWall` 0x180A5C9F0: 2·|sin|·distance,
the angle between line and wall at the far crossing). A tighter slip has no through blades and no rail in their place
(slip 915 of the Oxford to Paddington route).

**Double slip** (`cDoubleSlipPattern`, nodes 0 to 3 round node 4; each outer node's connections are outer,
inner (to the middle), through). `getJunctionRibbons` (0x180AE0FB0) hands ten ribbons to
`createDoubleSlipJunction` (0x180A4CF80), which makes the junction. The builder's four profiles run from the
same end (confirmed): profile 0 = outer 0 (inwards), inner 0, inner 2, outer 2; profile 1 = outer 3, inner 3, inner 1, outer 1;
profile 2 = through 0 to 1; profile 3 = through 3 to 2. Only the last stretch of each outer ribbon is used: its
*drawn length* is the ribbon's `resampleProfile` limit (field +36 of the record, the lesser of the limit and the
ribbon's length). With L = half gauge + 1.25 SleeperGaugeExt, for the pairs of arms (0, 3) and (2, 1), looked at
from the middle outwards as inner then outer ribbon: the first crossing of arm a at -L with arm b at +L
gives distances (da, db) (if none, both are the lesser of inner + outer length); the over-reach of arm a is
max(0, da - inner a) and of b max(0, db - inner b); the first crossing of the two at ∓half gauge gives (ha, hb)
and the limit of arm a becomes max(over-reach, guard + ha + flare - inner a), the same for b, rounded up to a whole
metre (zero stays zero). If the half-gauge crossing is missing there is no dressed junction. Block dwords 9 to 12
(the only ones the rails read) are: drawn(outer 0), drawn(outer 0) + inner 0 + inner 2, drawn(outer 3),
drawn(outer 3) + inner 3 + inner 1. The block's flare length and offset are whole here (the three-way halves
them), the pieces halve them.

**Single slip** (`cSingleSlipPattern`: nodes 0 and 1 are switches, node 2 the middle with four connections).
Seven ribbons: outer 0, inner 0, the two lone ribbons X and Y that leave the middle, inner 1, outer 1, through
0 to 1 (`getJunctionRibbons` 0x180ADB2E0, `createSingleSlipJunction` 0x180A4AA00). Profile 0 = outer 0 (inwards),
inner 0, X; profile 1 = Y (inwards), inner 1, outer 1; profile 2 = through. Limits, with no rounding: the
crossing of [inner 0, outer 0] at -L with Y at +L gives (da, db): outer 0 is drawn max(0, da - inner 0), Y is drawn
db; the crossing of X at -L with [inner 1, outer 1] at +L gives (da, db): X is drawn da, outer 1 max(0, db - inner 1).
(Without a crossing, both distances are the lesser of the two lengths.) The builder reads two numbers, set by
`cDressedJunctionSingleSlip::buildGeometry`: the drawn length of outer 0 (block dword 9 in the tables) and
the drawn length of Y plus inner 1 (dword 12).

`crossing → plane`: a piece whose start plane comes from a crossing that was not found keeps nothing.

## Open questions
- `VStride` = 0. Which side is positive.

## Related text file
`dev/crossSections.txt` is an older text version: per section a name, a texture
name, the stride, a segment count, then pairs of (across, up, u) points. It also
shows metres and a stride of 5.333.
