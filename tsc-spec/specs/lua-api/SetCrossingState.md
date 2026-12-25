# SetCrossingState

Status: draft
Script types: level crossing
Direction: called by script
Subsystem: (tbd)

## Registered by
- Level crossing (`Network::cLevelCrossingComponent`; access: `Call("SetCrossingState")`; IDB `Network::cLevelCrossingComponent::Lua_SetCrossingState`)

## Signature
`SetCrossingState(state) -> nothing`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| state | number | 0 to 4 |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Stores the state on the crossing (+80). State 0 also opens the road and state 2 closes it (each runs `SetRoadOpen` over the crossing's linked items). States 1, 3 and 4 only store the number.

## Timing
Immediate.

## Edge cases
A value above 4 hits an assertion, then is stored.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by Level crossing (S02 captures); no call traced.

## IDA references
- `Network::cLevelCrossingComponent::Lua_SetCrossingState` 0x180b05bf0

## Open questions
None. Names of the states and the rest of the crossing: [../level-crossings.md](../level-crossings.md).
