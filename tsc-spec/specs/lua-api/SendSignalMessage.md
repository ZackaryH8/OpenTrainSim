# SendSignalMessage

Status: draft
Script types: signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("SendSignalMessage")`; IDB `Network::cSignalComponent::Lua_SendSignalMessage`)

## Signature
`SendSignalMessage(message, argument, direction, link, index) -> boolean?, boolean?`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| message | number | message type |
| argument | string | optional payload, "DoNotForward" asks the receiver not to pass it on |
| direction | number | 1 = forwards, -1 = backwards, relative to the link |
| link | number | facing of the receiving link relative to this one, 1 = same, -1 = opposite |
| index | number | link to send from |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | boolean? | - | signal found |
| 2 | boolean? | - | end of track reached |

## Behaviour
Goes to the next or previous signal link. The SDK says links of the same signal are ignored; the game does **not** ignore them (IDA and capture). Delivered synchronously as `OnSignalMessage(message, argument, -direction, receivingLinkIndex)` (direction kept when `link < 0`); `message < 0` delivers nothing and only probes. Full rules: [signalling.md](../signalling.md) (read in IDA, `Lua_SendSignalMessage` 0x180AE61B0).

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/signalling-function-reference
- Dovetail SDK docs, "Basic Signal Scripting"

Name: registered in GameManagerVC64.dll. Trace: offered by Signal (S02 captures); no call traced.

## Open questions
- Lua types of the two return values.
