# Add-on pack scrambling (`.sbn`, scrambled model blobs)

Status: draft
Evidence: all 1,713 scrambled `.GeoPcDx` files in 15 packs decode (indices inside the vertex
range in 1,713 of 1,713; vertex floats that are plausible go from 17% to 98% of words). `_.sbn` is
checked byte for byte against the `_.bin` that one pack ships beside it. Rules marked IDA are from
the code.

## What is scrambled
- `_.sbn` in a pack folder (`Assets/<provider>/<product>/`): the pack's blueprint
  (`cBlueprintLoader` → `cDLCBlueprint`), whole file. Holds `EncryptionKey`, a string of 32 to 64
  characters. `_.sbn.MD5` is the MD5 of the file. `RSC/MPPlatformClutter01` also ships the plain
  `_.bin`, which is how the rule below was checked.
- The vertex and index blobs of the pack's [models](geopcdx.md). The SERZ structure around them is
  plain, and so are the counts (`NumVertices`, `NumIndices`), so a file parses but its data is noise.

## `_.sbn`
RC4 over the whole file. The key is the 16 bytes of MD5 over `phrase ‖ seed`:

- `seed`: for the file name (`_.sbn`, no folder) take the 32-bit signed hash h ← byte + 37·h over
  its bytes (bytes as signed chars), then |h|. It is 180,536,504 for `_.sbn`.
- `phrase`: ten fixed 20-character strings, the one at index seed mod 10. Seed mod 10 = 4 for
  `_.sbn`, so only that one is measured; the others are read from the code (IDA).
- `seed` goes after the phrase as 4 bytes, little-endian.

This is the same wrapper that the system's crypto provider is used for (IDA: MD5 hash, then
`CryptDeriveKey` to RC4 with the default 128-bit key length).

## Model blobs
RC4 with key = MD5 of the pack's `EncryptionKey` (the string's bytes, no terminator). One continuous
stream per file, starting at byte 0 of the first vertex buffer's blob: the vertex buffers in list
order, then the index buffer. (An index buffer after a restart fails every test; after the vertex
bytes it passes every one.) Blob sizes are unchanged, so the counts stay valid.

Pack keys differ; `Class91Addon` and `Class91Pack02` share one.

## Which files are scrambled
Almost all files in these packs, but not all: 7 are plain (`ParticleGizmo`, `SoundEmitter`,
`Mod_trk_TPWS`, `linterna`), apparently copies of stock files. Nothing in the file tells them apart
(same fields, same blob layout), and the code that decides was not found. Loaders should read the
file as it is first and use the key only if that fails (indices or vertices out of range): a
scrambled file fails that test every time in the data seen.

## Open questions
- How the original knows which files to unscramble.
- The other nine phrases are untested.
- Whether other scrambled content exists (textures, `.bin` blueprints).

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| Key setup | `sub_180747990` | `0x180747990` | MD5 over phrase and seed, RC4 key from it |
| Phrase table | data | `0x1816278F0` | ten pointers to the phrases (stored ROT13) |
| Decrypt a read | `sub_180747CC0` | `0x180747cc0` | `CryptDecrypt` on a buffer |
| Seed from a name | `sub_180743350` | `0x180743350` | h ← c + 37·h over a path string |
