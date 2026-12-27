# UnlockControls

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:UnlockControls")`; IDB `cScenarioManager::Lua_UnlockControls`)

## Signature
`UnlockControls() -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Clears the flag that `LockControls` sets.

## Timing
At once.

## Edge cases
Not locked: nothing happens. Controls locked one by one with `LockControl` stay locked.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- None.
