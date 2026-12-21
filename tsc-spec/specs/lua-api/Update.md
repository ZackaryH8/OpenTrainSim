# Update

Status: draft
Script types: all (inferred, unconfirmed)
Direction: called by game (callback)
Subsystem: (tbd)

## Called by
- script state; engine simulation

## Signature
`Update(time) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| time | number | time since the last Update |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
(tbd)

## Timing
Every frame between BeginUpdate and EndUpdate; starts only once the route has loaded.

## Edge cases
(tbd)

## Evidence
Confidence: doc
- Dovetail SDK docs, "Basic Signal Scripting"

Name: string looked up by GameManagerVC64.dll. No trace yet.

## Open questions
- Unit of time is not stated (T02).
