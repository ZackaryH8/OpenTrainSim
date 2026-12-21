# Get

Status: stub
Script types: engine sim (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine simulation (`cEngineSimComponent`; access: `Call("Get")`; IDB `cEngineSimComponent::Lua_Get`)
- Engine simulation sub-component (`cEngineSimSubComponent`; access: `Call("Get")`; IDB `cEngineSimSubComponent::Lua_Get`)

## Signature
`Get(?) -> ?`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
No public documentation found.

Name: registered in GameManagerVC64.dll. No trace yet.

## Evidence (capture 2026-12-20)
From the Class 166 engine script, in each of the three cars: `Get("TrainBrakeAssembly", "TrainAirPipePressure")` and
its reverse, `("BrakeAssembly", ...)`, `("Brake", ...)`, `("", "TrainAirPipePressure")`, `("TrainBrakeAssembly",
"CylinderPressure" / "MainResAirPipePressure" / "AuxResPressure")`: every call returned with status ok and no
value. The engine side (`cEngineSimComponent::Lua_Get`, 0x180bd1ba0) takes two strings, treats a second string of
`EngineIO` specially, builds a name from the two, finds a named child of the component and calls a function of that
name on it; the working form is not known (stock scripts only use `Get("InitValue", ...)` and `Get("EngineSim",
...)`, on the sub-component version).

## Open questions
- Args and returns.
