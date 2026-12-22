# Content archives (`.ap`)

Status: draft
Evidence: directories of all 25 archives (28,810 entries); the engine reads the 3 archives on this install (7,142 files), all stored, no ZIP64.

## Format
An ordinary **ZIP** file. Every entry is stored without compression and without
encryption. Folder entries are included. Separator is `/`.

## Behaviour
- Entry names are relative to the folder holding the archive, so
  `Assets/RSC/X/XAssets.ap` containing `Audio/a.dav` supplies `Assets/RSC/X/Audio/a.dav`.
- A folder may hold several archives (one route has four).
- Typical names: `<Product>Assets.ap`, `MainContent.ap`, `<Pack>Scenarios.ap`.
- Archives hold the same file types as loose folders. Some geometry, textures and
  audio exist only here.
- Lookups must ignore case and accept `\` for `/`.

## Open questions
- Does a loose file override an archived one? Order between archives?
- Archive entry times come from the ZIP DOS date (see [blueprints-pak.md](blueprints-pak.md)).
- Are compressed entries accepted?
