# Textures (`.TgPcDx`, `.TgXb`, `.TgP`)

Status: draft
Evidence: 1,129 files parsed, image sizes checked on 500. Container:
[../serz.md](../serz.md). Made by the shipped `ConvertToTG`.

## Structure
`cHcTextureGroup` → `Texture` list → `cHcTexture` (`Width`, `Height`, `Name`) →
`Data` → `cHcTextureData` → `Mip` list of `cHcImageDx`, and a nil `Palette`.
Nearly always one texture per file; one sample had five.

Each `cHcImageDx` has `Format`, `IsSwizzled` (always 0), `Width`, `Height` and a blob.

| Format | Data | Size |
|---|---|---|
| `HC_IMAGE_FORMAT_COMPRESSED` | 8-byte 4×4 blocks (DXT1) | ⌈w/4⌉·⌈h/4⌉·8 |
| `HC_IMAGE_FORMAT_COMPRESSED_EXPL_ALPHA` | 16-byte blocks (DXT3) | ⌈w/4⌉·⌈h/4⌉·16 |
| `HC_IMAGE_FORMAT_COMPRESSED_INTERP_ALPHA` | 16-byte blocks (DXT5) | ⌈w/4⌉·⌈h/4⌉·16 |
| `HC_IMAGE_FORMAT_COLA8888` | 32-bit with alpha | 4·w·h |
| `HC_IMAGE_FORMAT_COL888` | 32-bit, alpha unused | 4·w·h (not 3) |

The DXT3/DXT5 split is inferred from the names.

## Behaviour
1. Mips run from largest to smallest, each half the last. The chain may stop early
   (a 512² compressed texture had 8 levels, ending at 4×4).
2. `Name` is the original path and need not match the file's present location.
3. Sizes seen: 16 to 1024 (files over 1.5 MB were not sampled).

## Season variants
A texture `name.TgPcDx` may have files beside it for a season: `name_sp`, `name_su`, `name_au`, `name_wi`. Whether one is
used is in the texture's **name**, not in which files there are (IDA `cTextureLibrary::vf6` 0x180813f10 -> 0x18083a6e0):

1. The number in brackets before the file name (`..\textures\[08]roof`) is hexadecimal, read up to the first other
   character: 1 spring, 2 summer, 4 autumn, 8 winter. `cTimeOfDay::vf23` 0x18060d2e0 gives the texture library the
   season's bit (`cTextureLibrary::setSeason` 0x180814f70). If the number has it, the ending is added to the name; the
   table of endings is at 0x181638c00.
2. A number without the bit, or a name without a number, means the plain texture, also where a variant exists. Of 485
   names in the loose models of one installation whose texture has a `_wi` beside it, 65 have a number without the 8.
3. This goes for every texture asked for by such a name: models, lofts, lamp glares, the sky, text. Model names go
   through the same rule (`cGeometryLibrary::vf6`), but no `_wi` model is installed.
4. If the number has the bit and there is no such file, the original still asks for it. What it then shows is not known;
   the plain texture is taken here.
5. A fifth ending, `_ni` with bit 16, is for the night and would come before the season's. It needs a flag of the texture
   library (`vf14` 0x180815110) that nothing found sets: the one caller, the asset preview, clears it.

## Other extensions
- `.TgXb` (fonts only) and `.TgP` (one file) have the same structure. They
  sit beside `.TgPcDx` files of the same name (and usually the same size) but are not
  byte-identical. Probably another platform's copies; prefer the `.TgPcDx`.
- `.tmp` under track textures is a cut-off texture. Ignore it.
- `.TgDx` is an older, unrelated container: [legacy.md](legacy.md).

## Open questions
- Channel order of 8888 data (D3D order B,G,R,A assumed).
- `TextureBlob` field, seen rarely. Meaning of `_nm` and similar name suffixes.
