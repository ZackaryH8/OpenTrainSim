# ActivateEntity

Status: draft
Script types: ? (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Any entity (`cEntity`; access: `Call("ActivateEntity")`; IDB `cEntity::Lua_ActivateEntity`)

## Signature
`ActivateEntity(active) -> nothing`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| active | number | 1 activates; every other number deactivates |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Sets the object's active flag. Deactivating clears the flag, except for one kind of entity that first has to release what it loaded. Nothing happens while the entity's owner is locked. Activating an object of that kind loads it.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by Any entity (S02 captures); no call traced.

## IDA references
- `cEntity::Lua_ActivateEntity` 0x1806fb620
- `cEntity::vf21 (the work)` 0x1806f9bc0

## Open questions
- What the loading entity kind and the owner lock are.
