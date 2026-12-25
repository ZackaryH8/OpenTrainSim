# XML files

Status: draft

| Root | File | Form |
|---|---|---|
| `cScenarioProperties` | scenario folder | SERZ-style |
| `cRouteProperties` | route folder | SERZ-style |
| `cBlueprintLoader` | some assets | SERZ-style; same as the [binary blueprint](bin-blueprint.md) |
| `cRecordSet` | `Content/ConsistTemplates.xml` | SERZ-style; user-made consists |
| `Scenario_<id>` | `InitialSave.xml` | SERZ-style; see [bin-scenario.md](bin-scenario.md) |
| `ConfigContainer` | `config.xml`, `config_fullscreen.xml` | plain |
| `credits` | `Dialogs/` | plain |
| `NamedShaders`, `LegacyShaderFile` | `dev/` | plain; tools only |
| `Reflect` | `Temp/BlueprintSchema.XML` | plain; written by the game for the Blueprint Editor: [blueprint-schema.md](blueprint-schema.md) |

"SERZ-style" follows the rules in [../serz.md](../serz.md). Files may start with a
UTF-8 byte-order mark.

## cScenarioProperties
Id, localised name/description/briefing/start place, `ScenarioClass`, start time
(seconds), duration (minutes), date (day, month, year), season, weather blueprint,
rating, player-train list (name, engine blueprint and file, latitude/longitude,
which is the player), career rules, scenario conditions, deferred events, and the
sets of blueprints to preload. An `MD5` text field exists: [integrity.md](integrity.md).

## config.xml
Display adapter, size, refresh rate, windowed flag, vertical sync, multisampling,
and font name + size for several interface elements.

## Open questions
- Allowed values of `ScenarioClass`, `Season` and rating. → specs/scenarios.md
