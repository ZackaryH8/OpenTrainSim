# SetText

Status: draft
Script types: engine/scenery | scenario? (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Model nodes (any rendered object) (`cSceneryRender`; access: `Call("SetText")`; IDB `cSceneryRender::Lua_SetText`)
- Animated model (`cAnimObjectRender`; access: `Call("SetText")`; IDB `cSceneryRender::Lua_SetText`)
- Scenario-placed animated model (`cScenarioAnimRender`; access: `Call("SetText")`; IDB `cSceneryRender::Lua_SetText`)

## Signature
`SetText(text, set) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| text | string | new text |
| set | number | 0 = primary, 1 = secondary |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
- Resolves an optional child name from the Lua call target (`Call("ExtNumbers:SetText", text, 0)`)
  and hands the text to that child's renderer. `set` 0 is the primary named texture set, 1 the
  secondary. The latest text is kept per child and set, and applied to the model later.
- Every texture slot whose name **ends in** `primarynumber_N` (the texture's name, not the
  material's, any case; `secondarynumber_N` for set 1) gets the texture the named
  texture set holds for the N-th character **counted from the end** of the text: N = 0 is the
  last character. Only N below the text's length is written.
- Model nodes `primarydigits_C` and `decal_primarydigits_C` (`secondary...` for set 1), C from 1 to
  32: the one whose C equals the text's length is shown, the others are hidden. So `""` hides
  them all.
- The whole string is text, not metadata. The AP Class 365 sends unit number then vehicle number
  (`36550365896`): slots 0-4 are the vehicle number on the car sides, 5-10 the unit number on the
  cab end. Its trailers send 5 characters only.

## Timing
(tbd)

## Edge cases
- A character with no entry in the texture set leaves that texture unchanged.

## Evidence
Confidence: static analysis
- community TypeScript typings for the RailWorks API (local copy; origin URL not recorded)
- IDA: `cSceneryRender::Lua_SetText` (1808E7950) passes the text to the child renderer with the
  key `PrimaryText` or `SecondaryText`; `vf4_o72` (1808E6910) stores it; `sub_1808EAFE0`
  applies it (character order, node choice, missing entries), matching slots by name suffix
  through `sub_1809F1100`; `sub_1808EA5C0` finds the
  `primarydigits_1..32` nodes.
- AP Class 365 script `c365-numbers.lua` and its number decal model; viewer pictures of all four
  cars of a unit show the numbers the script computes.

Name: registered in GameManagerVC64.dll. Trace: offered by Animated model; Model nodes (any rendered object) (S02 captures).

## Open questions
- What a vehicle shows when no script calls `SetText`: whether the game writes the RV number
  itself, and how `NumberingFormat` picks its characters.
