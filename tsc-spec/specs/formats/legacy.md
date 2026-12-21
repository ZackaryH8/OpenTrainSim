# Older Kuju files (`.IGS`, `.TgDx`, `.ace`, `.fbk`, track text files)

Status: stub
A handful of leftovers. None is needed to run shipped content, as far as is known.

## `.IGS` (3 files)
Model source for `ConvertToGEO`. Starts `KIGF`, a u32 (151 in all three, probably a
version), then a `SHAPE` block with fixed-size material records. Not decoded.

## `.TgDx` (1 file)
Early texture container.
1. Text header ended by byte 26: `KUJUMAGIC`, version numbers, copyright, kind.
2. `HIER`, then a u32 size equal to the rest of the file.
3. Chunks: four-letter tag, u32 size, data. Seen: `NAME` (length-prefixed names),
   `STRS` (strings), `LABS`, `ENUM`, `ERUL` and `ARUL` (schema rules), `ELEM` (data).

The file therefore carries its own schema; SERZ replaced it.

## `.ace` (1 file)
Microsoft Train Simulator texture: starts `SIMISA@F`, u32 unpacked size, `@@@@`,
then zlib data. The shipped `ConvertToTG` still reads `.ace`, and creators use it as
source, but the game loads the converted [.TgPcDx](tgpcdx.md).

## `.fbk` (1 file)
Text, starts `SIMISA@@@@@@@@@@`. Bracketed render-state settings from the same era.

## `dev/trackEg1`, `trackEg2`, `JunctionCrossing.txt`, `crossSections.txt`
Plain-text developer samples of track sections and crossings.
[xsec.md](xsec.md) covers the last.
