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
- **Nothing written.** A model with a named texture set starts with the text `"0"` for both sets and marked changed
  (the last calls of the constructor, 0x1808E48D0, assign `+0x2B0` and `+0x2B8`; the flag byte `+0xAA` starts at 1).
  Its first render applies them: of each set's digits groups only `primarydigits_1` and `secondarydigits_1` show, with
  the texture for `0` in slot 0. So an unwritten number plate shows a single 0 if it has a group for one digit, else
  nothing, and never the model's own placeholder digits. Only `SetText` and `StoreText` change the texts later. A
  model for which neither texture set loads collects no digits nodes and is left as modelled.

## Evidence
Confidence: static analysis
- community TypeScript typings for the RailWorks API (local copy; origin URL not recorded)
- IDA: `cSceneryRender::Lua_SetText` (1808E7950) passes the text to the child renderer with the
  key `PrimaryText` or `SecondaryText`; `vf4_o72` (1808E6910) and `cSceneryRender::StoreText` (1808EAFB0) store it and set the
  changed flag `+0xAA`; `cSceneryRender::ApplyText` (1808EAFE0, from `cSceneryRender::vf3_o48` and
  `cAnimObjectRender::vf3_o56`) applies it only while that flag is set (character order, node choice, missing entries), matching slots by name suffix
  through `sub_1809F1100`; `cSceneryRender::SetupTextNodes`
  (1808EA5C0, from `cSceneryRender::vf20`) loads the texture sets and finds the
  `primarydigits_1..32`/`secondarydigits_1..32` nodes; the constructor (1808E48D0) starts the flag at 1 and both texts at `"0"`.
- AP Class 365 script `c365-numbers.lua` and its number decal model; viewer pictures of all four
  cars of a unit show the numbers the script computes.

Name: registered in GameManagerVC64.dll. Trace: offered by Animated model; Model nodes (any rendered object) (S02 captures).

## Open questions
- A vehicle whose scripts never call `SetText` shows its RV number: the game pushes the number
  string to `PrimaryText` (consist.md, `SetRVNumber` / `InitNodeLightsAndNumberText`). Open: what a
  non-empty `NumberingFormat` changes about the characters.
