# SendConsistMessage

Status: draft
Script types: engine | engine/wagon | signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("SendConsistMessage")`; IDB `Network::cSignalComponent::Lua_SendConsistMessage`)
- Rail vehicle (all) (`cRailVehicle`; access: `Call("SendConsistMessage")`; IDB `cRailVehicle::Lua_SendConsistMessage`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("SendConsistMessage")`; IDB `cRailVehicle::Lua_SendConsistMessage`)

## Signature

### Signal

`SendConsistMessage(message, argument, direction) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| message | number | message type |
| argument | string | optional payload |
| direction | number | documented as not used |

| Return | Type | Units | Meaning |
|---|---|---|---|

### Rail vehicle (all), Engine (adds to rail vehicle)

`SendConsistMessage(message, argument, direction) -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| message | number | message ID, 0-100 reserved |
| argument | string | payload |
| direction | number | 0 = vehicle in front, 1 = vehicle behind |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 1 if there was a next/previous vehicle |

## Behaviour

### Signal

Sends to the consist the signal is handling (during `OnConsistPass` or a consist message). Lua order is
`(message, argument)`. The game reads the number: 15 reaches the engine script as `OnCustomSignalMessage(argument)`; 11 is
the built-in AWS, 12 TPWS, 14 a signal passed at danger; others do nothing. See [signalling.md](../signalling.md).

### Rail vehicle (all), Engine (adds to rail vehicle)

Triggers OnConsistMessage in the neighbouring vehicle.

Static analysis (`cRailVehicle::Lua_SendConsistMessage`, 0x180c11d80; arguments are popped last first):
- `direction` 0 picks the neighbour on the sender's front side and 1 the one behind, **as the sender faces**: a
  flipped sender swaps the two.
- If the receiver's orientation differs from the sender's, the direction is turned (0 <-> 1) before the receiver
  is called, so the receiver hears it in its own terms and forwarding it on keeps it going the same way.
- The neighbour's `OnConsistMessage` is called at once, before `SendConsistMessage` returns.
- Returns 1 if there was a neighbour on that side, else 0 (nothing is sent). Pushed like `GetIsPlayer`'s result (a capture shows a number).

## Timing

### Signal

Documented as safe only while handling a consist pass.

### Rail vehicle (all), Engine (adds to rail vehicle)

(tbd)

## Edge cases
(tbd)

## Evidence

### Signal

Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/signalling-function-reference

### Rail vehicle (all), Engine (adds to rail vehicle)

Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Engine (adds to rail vehicle); Rail vehicle (all); Signal (S02 captures); no call traced.

## Open questions
- No call traced.
