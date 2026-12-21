# <PublicLuaFunctionName>

Status: stub | draft | verified | frozen
Script types: engine | signal | scenario | ...
Direction: called by script | called by game (callback)
Subsystem: (link to specs/<subsys>.md)

## Signature
`Name(arg1, arg2) -> ret`

| Arg | Type | Units | Range / allowed values | Meaning |
|---|---|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Plain-language rules. Formulas as maths.

## Timing
When it may be called / when the game calls it; effect latency (same tick? next tick?).

## Edge cases
Wrong arg types, unknown names, nil, out of range, called before Initialise, ...

## Evidence
Trace files and tq commands (summaries only). IDA function name and address.

## Open questions
- ...
