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
A texture `name.TgPcDx` may have files beside it for a season: `name_sp`, `name_su`, `name_au`,
`name_wi`. In that season the variant is shown in place of `name`; without one, `name` is. Models,
lofts and blueprints keep naming `name`, so buildings, trees, roads and track all change this way.
In one installation about 31,000 textures had a `_wi` sibling, 4,400 `_au`, 3,700 `_sp`, 170 `_su`.

The four endings, and `_ni` for night (not covered here), are strings in `GameManagerVC64.dll`
near `cTextureLibrary::setSeason`. That the engine applies them to every texture and falls back to
the plain name is inferred from the installed files; the code that does it was not read.

## Other extensions
- `.TgXb` (fonts only) and `.TgP` (one file) have the same structure. They
  sit beside `.TgPcDx` files of the same name (and usually the same size) but are not
  byte-identical. Probably another platform's copies; prefer the `.TgPcDx`.
- `.tmp` under track textures is a cut-off texture. Ignore it.
- `.TgDx` is an older, unrelated container: [legacy.md](legacy.md).

## Open questions
- Channel order of 8888 data (D3D order B,G,R,A assumed).
- `TextureBlob` field, seen rarely. Meaning of `_nm` and similar name suffixes.
