# GetAnimLength

Status: draft
Script types: scenario? (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Scenario-placed animated model (`cScenarioAnimRender`; access: `Call("GetAnimLength")`; IDB `cScenarioAnimRender::Lua_GetAnimLength`)

## Signature
`GetAnimLength(name) -> seconds`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | animation name |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | s | length, or -1 if there is no such animation |

## Behaviour
Length of the named animation of this scenario-placed object.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. No trace yet.

## IDA references
- `cScenarioAnimRender::Lua_GetAnimLength` 0x1809b4e30

## Open questions
- Names are matched case-insensitively by hash; no stock script call has been seen.
