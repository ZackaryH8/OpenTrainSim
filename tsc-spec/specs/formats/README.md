# File formats

Status: draft. Every extension found in the game folder on 2026-12-18 (about 22,000
loose files plus 28,800 archive entries) is listed here.

**How these were made.** From the files themselves and the shipped converters, not
from the game's code. Byte layouts here describe files on disk, which any user can
read; they are not memory layouts. Files already on this machine only: other add-ons
may contain more.

**Always identify a file by its first bytes.** The same extension can hold different
formats (`.bin`), and names lie (`.png` files that are JPEG).

| First bytes | Format |
|---|---|
| `SERZ` | [SERZ](../serz.md) |
| `2ULB` | [blueprint cache](blueprints-pak.md) |
| `NSBFont` | [bitmap font](nsbfont.md) |
| `PK` | [.ap archive](ap.md) |
| 27, `Lua` | [compiled Lua](luac-out.md) |
| `)2==` | [.dav audio](dav.md) |
| `<?xml` (after an optional UTF-8 mark) | [XML](xml-files.md) |

## Core game data

| Extension | Purpose | Container | Spec | Confidence |
|---|---|---|---|---|
| `.bin` | blueprints | SERZ | [bin-blueprint](bin-blueprint.md), [classes](blueprint-classes.md), [nested classes](bin-class-dictionary.md); planted areas: [asset-blocks](asset-blocks.md) | structure high, meanings low |
| `Temp/BlueprintSchema.XML` | every blueprint class's fields, types, enums, units (written by the game) | XML | [blueprint-schema](blueprint-schema.md) | structure high; its defaults are not load fallbacks |
| `.bin` | route tiles, networks | SERZ | [bin-route](bin-route.md) | high |
| `.bin` | scenarios | SERZ | [bin-scenario](bin-scenario.md) | medium |
| `.pak` | blueprint cache | own | [blueprints-pak](blueprints-pak.md) | high |
| `.bin` | fonts | own | [nsbfont](nsbfont.md) | medium |
| `.GeoPcDx` | models | SERZ | [geopcdx](geopcdx.md) | high |
| `_.sbn` | pack blueprint with the key for scrambled models | RC4 | [pack-encryption](pack-encryption.md) | high |
| `.TgPcDx` `.TgXb` `.TgP` | textures | SERZ | [tgpcdx](tgpcdx.md) | high |
| `.XSec` | swept cross-sections | SERZ | [xsec](xsec.md) | high |
| `.ban` | animations | own | [ban](ban.md) | high |
| `.dav` | audio | masked WAV | [dav](dav.md) | high |
| `.proxybin` `.proxyxml` | sound control | SERZ / XML | [proxy](proxy.md) | high |
| `.dcsv` | curves | XML | [dcsv](dcsv.md) | high |
| `.lan` | translations | own | [lan](lan.md) | high |
| `.lua` `.out` `.luac` | scripts | text / Lua 5.0 | [luac-out](luac-out.md) | high |
| `.ap` | archives | ZIP | [ap](ap.md) | high |
| `.xml` | properties, config | XML | [xml-files](xml-files.md) | medium |
| `.dlg` `.ed` | old interface | own | [dlg](dlg.md) | low |
| `.MD5` `.sbn` `.pi` | integrity, packages | own | [integrity](integrity.md) | identified only |

## Supporting files

| Extensions | Spec |
|---|---|
| images, video, Flash, fonts, cursors, HTML, JSON, documents | [standard-media](standard-media.md) |
| shaders and SilverLining data | [shaders](shaders.md) |
| `.IGS` `.TgDx` `.ace` `.fbk`, track text samples | [legacy](legacy.md) |
| `.ia` (animation source) | not shipped; input of [.ban](ban.md) |
| `.tmp` | a cut-off texture; ignore |

`verify_cache_key` (no extension) is an empty file of unknown purpose.

## Rules common to all
- Little-endian throughout.
- Paths inside files use `\` and do not match on-disk case: compare without case.
- Never rely on padding or filler bytes; several formats contain uninitialised memory.
- Some shipped files have newline damage (byte 10 → 13, 10): see [proxy](proxy.md).
