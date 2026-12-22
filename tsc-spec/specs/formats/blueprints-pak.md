# Blueprint cache (`Blueprints.pak`)

Status: draft
Evidence: IDA; all 11 paks on this install parsed and compared with their files (7,837 entries).
Not traced in the running game.

## Purpose
A cache of the compiled blueprints of one product (`Assets/<provider>/<product>/`), so the game reads
one file instead of thousands. `Blueprints.PreLoad.pak` is the same format for the preload folders.
It holds nothing that the folder does not: in the normal mode the game throws it away if it differs.

## Format
Little-endian. Header, 20 bytes:

| Offset | Content |
|---|---|
| 0 | `2ULB` |
| 4 | u32 version, 1 |
| 8 | u32 entry count |
| 12 | u32 size of the whole file |
| 16 | u32 longest name or largest content, whichever is greater |

Then one 24-byte record per entry: u32 name length, u32 name offset, u32 content size, u32 content
offset, u64 file time (100 ns since 1601). Offsets are from the start of the file. Then all names
(no terminators, `\` separators, relative to the product folder), then all contents, both in record
order. A content is a byte copy of the `.bin` file.

The file time is the loose file's last write time, exactly. For a file in an `.ap` archive it is the
ZIP entry's DOS date and time taken as UTC (the NTFS extra field is ignored).

## Which files are in it
- `Blueprints.pak`: every `.bin` below the product folder, loose or archived, except the folders
  `PreLoad`, `TemplateRoutes` and `TemplateConsists`.
- `Blueprints.PreLoad.pak`: the `.bin` files of those three folders.
- The `.bin` ending is matched with case. A file that does not load as a blueprint is left out.

## Behaviour
1. A product's set first loads the `*.sbn` files in its folder, then the cache. A name that is already
   registered is not replaced.
2. Blueprint names are looked up without regard to case, with the ending written as `.xml`.
3. The cache is valid if: magic and version match; the header size is the file size; every entry's
   file exists with exactly the stored time; and every `.bin` that belongs in it (see above) is listed.
4. An invalid or missing cache, or one whose content fails to load, is rebuilt from the files and
   written again.
5. Command line: `-UseFastBlueprintCache` checks only magic, version and size;
   `-DontUseBlueprintCache` loads the folders and ignores caches.

On this install 10 paks match their loose files (or archive entries). `RSC/ECMLS` matches for every
entry but lacks 107 `.bin` files added after it was written, so rule 3 rejects it.

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| format, 4 | `cBlueprintSet::buildCacheFile` | 0x18082FDA0 | walk, filter, header and records |
| 4 | `cBlueprintSet::loadCacheFile` | 0x18082EDC0 | reads entries, registers, falls back to building |
| 3 | `cBlueprintSet::isCacheFileValid` | 0x18082DA50 | header, size, times |
| 3 | `cBlueprintSet::isDirectoryCovered` | 0x180831B60 | unlisted `.bin` check |
| 1 | `cBlueprintSet::loadBlueprints` | 0x18082CC40 | `*.sbn`, then `Blueprints.pak` or the folder |
| 1 | `cBlueprintSet::loadPreLoadBlueprints` | 0x18082E9D0 | the same for preload |
| 2 | `cBlueprintSet::loadFile` | 0x180831420 | one `.bin`; key with `.xml` |
| 5 | `cBlueprintSet::cBlueprintSet` | 0x18082C780 | cache mode at +264 |
| times | `cVArchivedDirectory::openArchives` | 0x180734A10 | DOS time of archive entries |

## Open questions
- Which mode a normal Steam start uses (the default is the full check; no launch option seen).
- Whether `.bin` files that fail to load make rule 3 reject the cache on every start.
