# Translations (`.lan`)

Status: draft
Evidence: structure checked on all 109 loose files.

## Purpose
Key → text table for one language. The language is the file name: `en`, `de`, `es`,
`fr`, `it`, `pl`, `ru`, `zh`, `zh-cn`. Found in `Languages/` (interface), each route
folder and each scenario folder.

## Layout (little-endian)
1. u32 number of entries n.
2. u32 position of the entry table (always 16).
3. u32 position of the key text block.
4. u32 position of the value text block.
5. n entries: u32 position of the key, u32 position of the value.
6. Key block: zero-terminated 8-bit strings.
7. Value block: UTF-16LE strings, each ended by a zero u16. The last one ends the file.

All positions count from the start of the file.

## Behaviour
- Keys are sorted **ignoring case**, in every file, which allows binary search.
  Comparison should therefore ignore case too.
- Keys are GUID text (routes, scenarios, blueprints) or identifiers such as
  `TS_TXT_TRAIN` (interface).
- In 54 of 109 files exactly 8 extra bytes sit between the entry table and the key
  block, so use the stored positions, not computed ones.

## Open questions
- Fallback for a missing key. Priority between scenario, route and `Languages/`.
