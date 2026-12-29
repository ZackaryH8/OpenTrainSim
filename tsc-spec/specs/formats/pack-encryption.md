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
- `phrase`: ten fixed 20-character strings, the one at index seed mod 10. Indices 0, 2, 4, 7 and 8
  are measured: every installed `.sbn` starts `SERZ` with its own index and no other (`_.sbn` is 4;
  other names, such as the blueprints in `Thomson/Class170Pack01`, give 0, 2, 7 and 8). 1, 3, 5, 6
  and 9 are read from the code (IDA), with no installed file to test them.
- `seed` goes after the phrase as 4 bytes, little-endian.

This is the same wrapper that the system's crypto provider is used for (IDA: MD5 hash, then
`CryptDeriveKey` to RC4 with the default 128-bit key length).

## Where the phrases are
In the game's own `plugins/GameManagerVC64.dll` (also in `GameManagerDX12_VC64.dll` and `GameManagerVC.dll`): ten
zero-ended texts of 20 characters, ROT13, 24 bytes apart, in seed order. No other row of ten has that shape in any of
the three, so a loader can find them without their address. They are not written down here.

## Model blobs
RC4 with key = MD5 of the pack's `EncryptionKey` (the string's bytes, no terminator). One continuous
stream per file, starting at byte 0 of the first vertex buffer's blob: the vertex buffers in list
order, then the index buffer. (An index buffer after a restart fails every test; after the vertex
bytes it passes every one.) Blob sizes are unchanged, so the counts stay valid.

Pack keys differ; `Class91Addon` and `Class91Pack02` share one.

## Which files are scrambled
Almost all models in these packs, but not all: 17 are plain, among them `ParticleGizmo`,
`SoundEmitter`, `invisible`, `linterna` and some scenery in GEML and Liverpool–Manchester. Nothing
in the file tells them apart (same fields, same blob layout).

The original decides by folder, not by file (IDA). The geometry constructor (`cRSGeometry::ctor`,
0x1808376C0) asks the blueprint library (`cBlueprintLibrary::vf20`, 0x18080FF20) for a cipher by
the geometry's path. The library looks up the first two components after `Assets\`
(`Assets\<provider>\<product>`) in its table of packs that have an `EncryptionKey`, and if found
returns a new `cBlobCipher` (0x18111F720: MD5 of the key string, RC4). Every raw blob read
(`cDeltaBinarySerializationStream::vf3`, 0x181111A70) is then decrypted in place, one RC4 stream per
file. No per-file flag was found, so by the code the plain files come out as noise in the original;
this has not been looked for in the running game.

A loader should read the file as it is first and use the key only if that fails (indices or
vertices out of range). This reads all the installed models of the keyed packs.

## Open questions
- Whether the game really shows the plain files of a keyed pack as noise.
- Whether other scrambled content exists (textures, `.bin` blueprints).

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| Key setup | `sub_180747990` | `0x180747990` | MD5 over phrase and seed, RC4 key from it |
| Phrase table | data | `0x1816278F0` | ten pointers to the phrases (stored ROT13) |
| Decrypt a read | `sub_180747CC0` | `0x180747cc0` | `CryptDecrypt` on a buffer |
| Seed from a name | `sub_180743350` | `0x180743350` | h ← c + 37·h over a path string |
| Asks for the cipher | `cRSGeometry::ctor` | `0x1808376C0` | every geometry, by its path |
| Cipher for a geometry's path | `cBlueprintLibrary::vf20` | `0x18080FF20` | pack lookup by folder prefix; builds the cipher |
| Key to RC4 / decrypt a blob | `cBlobCipher::cBlobCipher`, `Decrypt` | `0x18111F720`, `0x18111F910` | MD5 of the key string, `CryptDeriveKey` |
| Blob read | `cDeltaBinarySerializationStream::vf3` | `0x181111A70` | reads, then decrypts if a cipher is set |
