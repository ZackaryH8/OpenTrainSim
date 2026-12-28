# ActivateEntity

Status: draft
Script types: any script attached to an object
Direction: called by script
Subsystem: script-lifecycle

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
Switches the object the call reaches (the script's own, or a named child) on or off. Each of an object's
components (model, lights, sounds, particle emitter, script, collision and so on) is told:

| Component | Off | On |
|---|---|---|
| Model | taken out of the scene, with its marker | put back |
| Point light | turned off and unregistered | registered; lit unless it is a night light and it is day |
| Sound | stopped | started, if it starts by itself |
| Particle emitter | removed from the particle manager | added again |
| Script | taken off the script manager's lists, so no more `Update` | put back; the script keeps its variables |

1. Nothing at all happens to an object whose blueprint is missing.
2. Activating sets the object's active flag, then switches its components on if they are off and the
   object is free to run (no hold on it, and the same of every owner above it). Otherwise only the
   flag changes.
3. Deactivating first switches the components off. If any component refuses, nothing else changes.
   The flag is cleared only if the object is **not** free to run; for an ordinary object it stays set.
4. Repeating the present state does nothing.
5. The object's children are switched with it, and theirs in turn: the component that holds them passes the call on
   to each child whose active flag is set. By rule 3 a child switched off by itself usually keeps that flag, so
   switching its parent off and on again switches the child on too. A child already in the wanted state is passed
   over with all it holds, and a child can be switched on inside a parent that is off.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-27). Not traced, and no loose script in the install calls it (compiled
scripts were not searched).

## IDA references
- `cEntity::Lua_ActivateEntity` 0x1806fb620
- `cEntity::SetActive` 0x1806f9bc0 (active flag at +0xA8)
- `cEntity::SetComponentsActive` 0x1806fa600 (flag 4 of +0x50; asks each component's `Activate` first)
- `cEntity::IsActive` 0x1806f8360, `cEntity::AreComponentsActive` 0x1806f8350, `cEntity::GetOwner` 0x1806f9c80
- `cEntity::vf11` 0x1806f8460: the "free to run" test (hold count +0x54, then the owner)
- `cEntityContainer::Activate` 0x1806f4460: passes it on to the children
- `cEntityBlueprint::IsMissing` 0x1806bbf70, `cMissingEntityBlueprint::IsMissing` 0x1806fe530
- `cSceneryRender::Activate` 0x1808e5c60, `cPointLightComponent::Activate` 0x1809bc5c0,
  `cSoundComponent::Activate` 0x180d1ca70, `cEmitterComponent::Activate` 0x180b50270,
  `cScriptComponent::Activate` 0x180d09830 (`cScriptManager::AddScript` / `RemoveScript`)

## Open questions
- What raises the hold count at +0x54.
- That a reactivated script's `Update` resumes without a new `BeginUpdate` is inferred, not traced.
