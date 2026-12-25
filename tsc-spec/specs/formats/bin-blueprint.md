# Asset blueprints (`Assets/**/*.bin`)

Status: draft (structure), stub (field meanings)
Evidence: census of 8,200+ blueprint files. Container: [../serz.md](../serz.md)

## Purpose
One file describes one placeable or usable thing: an engine, a wagon, a signal, a
sound, a weather pattern. 87 classes were seen:
[blueprint-classes.md](blueprint-classes.md); their nested classes are in
[bin-class-dictionary.md](bin-class-dictionary.md).

## Structure
Root `cBlueprintLoader` → field `Blueprint` → exactly one blueprint object, whose
class says what the thing is.

Common shape of the larger classes:

| Field | Holds |
|---|---|
| `Name` | internal name |
| `BrowseInformation` | editor browser entry: localised display name, description, category, where it may be used |
| `RenderComponent` | geometry path, textures, animations, shadow and detail options |
| `_object` | the same render blueprint in a signal (`cSignalBlueprint`, a `cSceneryRenderBlueprint`): geometry and the `PrimaryNamedTextureSet` / `SecondaryNamedTextureSet` of its number plate |
| `PosOriComponent` | position/orientation options |
| `ContainerComponent` | child blueprints attached at a transform |
| `ScriptComponent` | Lua script path |
| `ControlContainerComponent`, `EngineSimulationContainer`, `RailVehicleComponent`, `CargoComponent` | rail vehicles only |

## Referring to other files
- **Blueprint reference**: `iBlueprintLibrary::cAbsoluteBlueprintID` holds a
  `Provider`, a `Product` and a `BlueprintID` path. The three joined under
  `Assets/` give the file. The path is stored with an `.xml` ending in some data;
  the shipped file is the `.bin`.
- **Asset path**: a plain string relative to `Assets/`, backslash-separated,
  usually without extension (geometry, animation, textures).
- Paths do not match on-disk case. Lookups must be case-insensitive.

## Localised strings
`Localisation::cUserLocalisedString` has one string field per language (English,
French, Italian, German, Spanish, Dutch, Polish, Russian, sometimes more), a list
`Other`, and `Key`, a GUID or identifier looked up in a [.lan](lan.md) file.

## Booleans
Many blueprint switches are strings `eTrue` / `eFalse`, not `bool`.

## Quick Drive loco groups

Quick Drive lists ready-made trains under a **loco group** first, then the trains in it
(`QuickDriveInterface::RequestLocoGroups` / `GetLocoGroups`, IDA 2026-12-19). A consist is put in
the group named by its own `cConsistBlueprint` `LocoName` (localised text, e.g. "Class 91 (IC225)"),
matched case-insensitively (`sub_180CE2A50` in `cQuickDriveManager.cpp`). When the game's metadata
database has an entry for the consist, its `GroupName` replaces that. Groups also carry
`FilterTags`, `Countries`, `ImagePath`/`InfoPath` artwork from the metadata, which a local install
does not need. The 226 non-steam trains of the installed packs fall into 18 groups by `LocoName`.

## Clocks
`cDigitalClockBlueprint` and `cAnalogClockBlueprint` objects show the time of day. The engine
drives them (no script); both act only when the whole second changes.

- Digital (`cDigitalClockUpdate::vf3_o56`, 18060B510): sends `PrimaryText` = `"%02d%02d"` hours
  (0-23, not wrapped to 12), minutes, and `SecondaryText` = `"%02d"` seconds to the model, which
  draws them as `SetText` does (lua-api/SetText.md). The two named texture sets are in the
  `UpdateComponent`, and their `TextureID`s are paths from `Assets`.
- Analogue (`cAnalogClockUpdate::vf3_o56`, 18060AB40): sets the `AnimSet` animations by their
  index to a fraction of their length: 0 = time over 12 hours, 1 = time over 1 hour, 2 = seconds
  over 60. A hands object with two entries has no second hand.

## Open questions
- Fallback when a language is empty (English? `Key`?).
- Units of every physical field: to be covered by the subsystem specs.
- Does a loose file win over the same path inside an [.ap](ap.md)?
