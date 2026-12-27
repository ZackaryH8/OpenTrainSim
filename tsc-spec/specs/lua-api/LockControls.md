# LockControls

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:LockControls")`; IDB `cScenarioManager::Lua_LockControls`)

## Signature
`LockControls() -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Sets one flag. While it is set the game ignores the keys that drive the train and the mouse on the controls. Scripts can
still move controls. `UnlockControls` clears it; calls do not add up.

## Timing
At once, until `UnlockControls`.

## Edge cases
None found.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- None.
