# GetSimulationTime

Status: draft
Script types: scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Scripted scenery object (`cScriptComponent`; access: `Call("GetSimulationTime")`; IDB `cScriptComponent::Lua_GetSimulationTime`)

## Signature
`GetSimulationTime() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | s | simulation time (documented as an integer) |

## Behaviour
Available to **every** script (engines and wagons included), not just scenery: the 375's generic
`OnControlValueChange` wrapper calls `Call("GetSimulationTime")` and behaves differently when it returns nothing.
Static analysis (`cScriptComponent::Lua_GetSimulationTime`, 0x180d08490): returns the simulation timer as a float
(seconds). A second clock (time of day) is compared with it only to log "Detected drift" over one second.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/signalling-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Scripted scenery object (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.
