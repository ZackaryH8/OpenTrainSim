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
- **Loose beats archived** (IDA): before treating a path as inside an archive, `cVArchivedDirectory::ResolveArchivePath`
  (0x180735BB0) calls `GetFileAttributesA` on it and returns "not archived" if a regular file exists there; only
  then does `cFxFileSystemRouter::Route` (0x180730400) pick the archive file system. A folder lookup (stat) asks the
  archives first and falls back to the OS.
- **Archives of one folder**: `cVArchivedDirectory::openArchives` (0x180734A10) enumerates `<folder>\*.ap` with
  `FindFirstFileA`/`FindNextFileA` (the file system's order, alphabetical on NTFS) and adds each archive's entries to
  one name map; a name already present is overwritten, so **the later archive wins**. Only archives directly in the
  folder count.
- **Compression**: entries are read with the standard minizip calls (`unzOpenCurrentFile`, `unzReadCurrentFile`); the
  game code never looks at the method, so a deflated entry is read like a stored one (none exist in the installed
  archives). Read-only: opening an archived path for writing goes to the OS.

## Open questions
- Archive entry times come from the ZIP DOS date (see [blueprints-pak.md](blueprints-pak.md)).
