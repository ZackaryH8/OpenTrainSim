# BeginUpdate

Status: draft
Script types: scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Scripted scenery object (`cScriptComponent`; access: `Call("BeginUpdate")`; IDB `cScriptComponent::Lua_BeginUpdate`)

## Signature
`BeginUpdate() -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Asks the game to start calling the script's Update once per frame.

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
