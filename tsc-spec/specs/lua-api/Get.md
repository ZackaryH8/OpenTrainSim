# Get

Status: draft
Script types: engine sim (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine simulation (`cEngineSimComponent`; access: `Call("Get")`; IDB `cEngineSimComponent::Lua_Get`)
- Engine simulation sub-component (`cEngineSimSubComponent`; access: `Call("Get")`; IDB `cEngineSimSubComponent::Lua_Get`)

## Signature
`Get(component, name) -> value?`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| component | string | which part to ask |
| name | string | which value |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | see below; often no value |

## Behaviour
Two versions, by the object called.

- Engine simulation: calls the global function `Get<name>` in the script of the sub-component `component`, and returns its result as an integer. `EngineIO` as `component` returns nothing.
- Sub-component, by `component`:
  - `EngineIO`: nothing.
  - `ConsistInformation`: `name` = `Length` gives the constant 500; other names nothing.
  - `InitValue`: the initial value called `name` (compared without case); nothing if unknown.
  - `EngineSim`: calls `Get<name>` in the engine simulation's own script, integer result.
  - any other: calls `Get<name>` in the sibling sub-component of that name, integer result.

**Neither finds anything.** No code in the game ever fills the list of sub-components, so the first version always returns
nothing and the second can never be called.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. No trace yet.

## Evidence (capture 2026-12-20)
From the Class 166 engine script, in each of the three cars: `Get("TrainBrakeAssembly", "TrainAirPipePressure")` and
its reverse, `("BrakeAssembly", ...)`, `("Brake", ...)`, `("", "TrainAirPipePressure")`, `("TrainBrakeAssembly",
"CylinderPressure" / "MainResAirPipePressure" / "AuxResPressure")`: every call returned with status ok and no
value. Read against the code (above): the first string is the component, so each of these looks for a sub-component of
that name and calls its `Get<name>`; no value means there is no such component or function in the Class 166.
Stock scripts only use `Get("InitValue", ...)` and `Get("EngineSim", ...)`, on the sub-component version.

## IDA references
- `cEngineSimComponent::Lua_Get` 0x180bd1ba0
- `cEngineSimSubComponent::Lua_Get` 0x180bd3990

## Open questions
- None.
