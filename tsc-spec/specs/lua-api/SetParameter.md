# SetParameter

Status: draft
Script types: engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Sound component (`cSoundComponent`; access: `Call("<child>:SetParameter")`; IDB `cSoundComponent::Lua_SetParameter`)

## Signature
`SetParameter(name, value) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | audio parameter name |
| value | number | value |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Sets the named controller of the sound component's proxy (IDA `cSoundComponent::Lua_SetParameter` 0x180D1D5E0): a plain
`set`, so setting the value a controller already has is no change (sound.md, "Controllers"). Level crossings use it for
their bell and gate motor (level-crossings.md, "Sounds").

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. No trace yet.

## Open questions
- Confirm against a trace (S02).
