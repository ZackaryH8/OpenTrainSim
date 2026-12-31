# Route data (`Content/Routes/<route id>/**`)

Status: draft
Evidence: every loose tile of 7 routes loaded (`world` example `check`); 688 terrain tiles compared with their
neighbours. Container: [../serz.md](../serz.md). Class fields:
[bin-class-dictionary.md](bin-class-dictionary.md)

## Purpose
A route is a folder named by GUID. The world is cut into square tiles, one file
per tile and layer, so it can be streamed.

## Files

| Path | Root record | Content |
|---|---|---|
| `RouteProperties.xml` | `cRouteProperties` | name, id, settings ([xml-files.md](xml-files.md)) |
| `RouteInformation/` | — | HTML description per language, image |
| `<lang>.lan` | — | [translations](lan.md) |
| `Terrain/<tile>.bin` | `cHeightFieldTile` | heights |
| `MixMap/<tile>.bin` | `cMixMap` | ground texture blend |
| `Scenery/<tile>.bin` | `cDynamicEntity` list | placed objects |
| `Scenery/GlobalScenery.bin` | `cDynamicEntity` list | placed objects marked `Global` (large stations, landmarks); an id can also be in the tile's file, sometimes for a different object elsewhere on the tile |
| `ProceduralScenery/<tile>.bin` | `cProceduralSceneryTile` | painted scenery; some hold lofts |
| `Networks/Tracks.bin` | `Network::cTrackNetwork` | whole track network: ribbons, nodes, linked items |
| `Networks/Track Tiles/<tile>.bin` | curve containers | track geometry for the tile |
| `Networks/Roads.bin`, `Networks/Lofts.bin` | network | network id only |
| `Networks/Road Tiles/`, `Networks/Loft Tiles/` | ribbon containers | roads and lofts, geometry included |

*Static* (IDA): the game loads `GlobalScenery.bin` once when it opens the route (`cDatabase::vf13` 0x1807fe370), and
`cRecordSet::insertRecord` (0x180829550) takes every record without looking at its id, so both objects of a shared id are
made.

Tiled files use root `cRecordSet` → `Record` → a list of the objects above.
Any of them may instead live in the route's [.ap](ap.md) archive.

## Tile names and coordinates
1. A tile name is X then Y, each a sign and six digits (`-000063+000003`). The
   same numbers are stored inside (1 of 689 terrain tiles disagreed).
2. A tile is **1024 m** square.
3. A *far coordinate* is a whole tile number (`RouteCoordinate`) plus metres into
   the tile (`TileCoordinate`, 0 ≤ t < 1024): `position = 1024·tile + t`.
   This keeps precision over long routes. A far vector has X and Z; height is a
   separate float.

## Terrain heights
- Blob of 128 × 128 f32 heights in metres, so samples are 8 m apart.
- X increases along a row; Y increases row by row. The sample at column i, row j
  is at `x = 1024·X + 8·i`, `y = 1024·Y + 8·j`.
- Edges are **not** duplicated: the next sample after column 127 is column 0 of
  tile X+1. (Median step across an edge 0.15 m, inside a tile 0.14 m.)

## Mix map
- `TileX`, `TileY`, and a rectangle `RLeft/RTop/RRight/RBottom` in 8 m cells:
  left = 128·X, top = 128·Y, right = left + 128, bottom = top + 128.
- Blob of 98,304 bytes: 128 × 128 cells of three little-endian u16, one for each painted texture.
  Low 10 bits: number in the palette of the terrain blueprint, counted from 1; 0 = none. High 6 bits:
  signed strength, −32 to 31, used doubled (−64 to 62).
- How it is drawn: [../terrain.md](../terrain.md).

## Procedural scenery
`X`, `Y`, `DataSize`, and a blob. `DataSize` is not the blob's byte length.

## Placed objects
`cDynamicEntity` has `Name`, `EntityID` (GUID), `BlueprintID`, `ReskinBlueprintID`
and a list of `Component` objects. Older files have no `EntityID` or
`ReskinBlueprintID`, and a few decals have an empty `BlueprintID`. `cPosOri` gives position, three axis vectors
and height; others appear only for objects with that feature (render options,
lights, sound, script, water ([water.md](../water.md)), clocks).

## Networks
- A **ribbon** is one piece of track, road or loft: GUID, length in metres, height
  points (distance along, height, set-by-hand flag), bounding box and properties.
- Its geometry is a chain of curves: straight, arc (curvature, sign), easement
  (sharpness, offsets) and, for lofts, catenary. Each has a start point, unit start
  direction and length. Track curves sit in the track tiles, joined by ribbon GUID; all
  curves of a ribbon are in one tile. After a straight, `start + direction · length` is
  the next curve's start, within 5 cm for all track.
- A **node** lists connections: ribbon GUID + end (normalised position 0 or 1; one route has 1.00003).
  Junctions point to a fixed pattern (turnout, slips, 3-way, turntable…).
  The first node holds the pattern and the junction's other nodes refer to it.
- **Road junctions** (`cRoadTPattern`, `cRoadXPattern`, `cRoadCornerPattern`, in `Road Tiles`) hang on the
  arm ribbons instead (`FixedPatternRef` + `FixedPatternRibbonIndex`; the nodes' references are empty). The
  first ribbon holds the pattern, the others refer to it. Its `REntity` is a placed object whose blueprint
  (`cFixedNetworkBlueprint`, `GeometryID`) is the junction's model; no scenery file has it. The arms'
  sections name the same blueprint, which has no cross-section. A few junctions are also in a
  neighbouring tile's file, the copy at the same place but sometimes a little different in height or turn.
  The game draws every copy it has loaded: reading a pattern's `REntity` (setter `0x180aa59c0`, `0x180b37640`) sets the object
  up and makes it active at once, and neither the network nor the scenery manager compares ids or places.
  Turntables and traversers have the same `REntity` (not drawn by the engine yet).
  Different junctions of one file can share an `EntityID`.
- **Properties** cover a range `_start`–`_end` of a ribbon (speed limit primary /
  secondary, electrification, line type, direction, track rule, section blueprint)
  or a single `_offset` (signals, signs, mileposts).
- `cTrackNetworkSpecialCollision` holds a word (`On`), `cTrackNetworkRideQuality` a
  float (`LineUnevenness`).
- Objects beside the track are properties with an `Entity`. A signal has one property
  per link, told apart by `Index`, all sharing one entity.
- GUIDs are stored twice: two u64 values and a text form (`DevString`).

## Leftovers in shipped routes
- Curve containers with a null ribbon GUID, or with no curves.
- Ribbons with a length but no curves anywhere (52 in route 00000001, 437 in 00000003).
  They connect almost only to each other.
- Files of the wrong kind: `MixMap/-000047-00000{6,8,9}.bin` in route 00000001 hold
  procedural scenery, and its `Scenery/-000019-000002.bin` holds terrain.
- A terrain tile with no record: `+000022-000077.bin` in route 00000003.

## Open questions
- Units of speed limits. Procedural scenery blob.
- Which is trusted if a file name and its inner tile numbers differ?
- Exact easement formula → specs/track.md.
