# SERZ container (`.bin` and most game data)

Status: draft
Related: [formats/README.md](formats/README.md) (which extensions use it)
Evidence: file behaviour only. 23,000+ shipped files parse to the last byte; 5
files (680,000 records) compared with the shipped converter's XML, 0 mismatches;
hand-made XML probes converted both ways. The string limit, `bool` and the `C` record were then read in
IDA (2026-12-21, "IDA references"); the rest is from file behaviour.

## Purpose
A compact binary form of an XML-like tree of typed objects. The shipped `serz`
tool converts it to and from XML. Nearly every game file except audio, textures
outside the engine, scripts and UI uses it, whatever the extension.

## Conventions
All integers and floats are little-endian; floats are IEEE 754. No padding or
alignment between records. "Name" and "string" below always mean a *string
reference* (see String table).

## File layout
1. Magic: the four characters `SERZ`.
2. u32, always 65536 in every file seen (probably version 1.0).
3. Records until end of file. There is no record count and no footer.

## Records
A record starts with either a *marker byte* 255 followed by a kind byte (a **new**
record), or a single byte 0–254 (a **repeat**, see Record table).

| Kind byte | Kind | "Shape" (stored once, remembered) | "Payload" (always written) |
|---|---|---|---|
| `P` 0x50 | Open element | name | u32 object id, u32 child count |
| `p` 0x70 | Close element | name | none |
| `V` 0x56 | Value | name, type name | the value |
| `A` 0x41 | Array | name, element type name | u8 element count, then the values |
| `R` 0x52 | Reference | name | u32 object id of the target |
| `N` 0x4E | Nil | none | none |
| `B` 0x42 | Blob | none | u32 byte count, then the raw bytes |
| `C` 0x43 | Size hint | none | u8 (always 0), u32 |

## String table
- A string reference is a u16. 65535 means a new string follows: u32 length, then
  UTF-8 text with no terminator. Any other value is the zero-based index of an
  earlier new string.
- Names, type names and string **values** all share this one table, numbered in
  order of appearance. The empty string is a normal entry.
- The table has no limit (the game starts with 16,384 entries and grows), but a
  reference is 16 bits, so only strings 0–65534 can be referred to. Later strings
  read normally when written in full. The game's writer does not check this:
  repeating string 65535 writes the "new string" marker with no string (a broken
  file), and repeating a later one writes its index modulo 65536 (another string,
  or for a remainder of 65535 a broken file).
- **The length counts characters, not bytes.** A reader must decode that many
  UTF-8 characters. (`Señal` has length 5 and takes 6 bytes.)
- Largest table seen: 2,598 strings.

## Record table
- Every new record, of every kind including `N`, `B` and `C`, takes the next slot
  in a table of 255 slots (0–254). Record number n (from 0) goes in slot
  n mod 255, so after 255 new records the oldest shape is overwritten.
- A repeat byte k means "same kind and shape as slot k"; only the payload follows.
- Repeats do not take a slot.

## Value types

| Type name | Size | Notes |
|---|---|---|
| `bool` | 1 | Any byte other than 0 is true (single values and arrays) |
| `sInt8` `sUInt8` | 1 | |
| `sInt16` `sUInt16` | 2 | |
| `sInt32` `sUInt32` `sFloat32` | 4 | |
| `sInt64` `sUInt64` `sFloat64` | 8 | |
| `cDeltaString` | string reference | |

## Meaning of the tree
1. Object ids tie `R` records to elements in the same file. 0 = no id (opening
   element) or null (reference). Other values are arbitrary; only equality matters.
2. Fields and objects alternate: an object element (class name) holds field
   elements; a field holds values, or further objects, or a list.
3. List elements have an empty name in shipped files.
4. Class names may contain `::`.
5. **Child count is advisory.** It normally counts direct children, but shipped
   files do not count a blob, the shipped converter does, and scenario save roots
   say 0. Readers should rely on the close record.
   **The close record's name is advisory too** (IDA). The game keeps the opening name. If
   the close name differs, it looks it up in a table of alternate type names; not found
   means the object loads as normal. The table has one entry, `cHcMaterial` =
   `cHcAnimatedMaterial`, so the load fails only if something other than a
   `cHcAnimatedMaterial` is closed as `cHcMaterial`. Objects of unknown types are skipped
   by counting open and close records, without looking at names. Some third-party
   blueprints are reported to have such mismatches.
6. The `C` record is a size hint, not part of the tree. The game's reader accepts
   it before any record, reads it, passes it to a hook that is empty and returns
   the record after it, so **skip it wherever it is**. It takes a slot like any new
   record. The u32 is 4 bytes for each object whose class has both flag bits 0x200
   and 0x400 (meaning not traced), plus the sizes of the blobs those objects and
   their children own; each object is counted once. In textures that is the blob
   size plus 8 or 12. It is absent from most files and the converter never writes
   it. Where seen: first in the file (textures), or first inside the root (all 79
   installed `InitialSave.bin`, value 4).

## XML form
- UTF-8, root carries the `d` namespace (`http://www.kuju.com/TnT/2003/Delta`) and
  `d:version="1.0"`.

| Binary | XML |
|---|---|
| Object id ≠ 0 | `d:id="…"` |
| Value | element text + `d:type` |
| Float value | also `d:alt_encoding` (the 8 bytes of the value as a float64, hex) and `d:precision="string"` |
| Array | `d:numElements`, `d:elementType`, space-separated text |
| Reference | `d:type="ref"`, text = target id |
| Nil | `<d:nil/>` |
| Blob | `<d:blob d:size="…">` hex text in groups of 8 bytes |
| `::` in a name | `-` |
| Empty name | `e` |

## What a bin → XML → bin round trip loses
- **Float precision**: the decimal text is used and `alt_encoding` is ignored, so
  values moved by up to 5 parts per million in the test files.
- Empty element names come back as `e`.
- The `C` record is dropped. Child counts now include blobs.
- Object ids, strings, integers, blobs and references survive unchanged.

## Edge cases
- Element without `d:type`: converted as a string.
- Text that is not a number in a numeric element: converted silently to 0.
- Unknown `d:type`: the converter reports success but writes a broken file, which
  then crashes it on the way back.
- Zero-length files exist under SERZ extensions; treat as "no data".
- Some shipped files are damaged by a text-mode copy that turned every byte 10
  into 13, 10. See [formats/proxy.md](formats/proxy.md).

## Writing
- Remembering shapes exactly as the reader does (255 slots, oldest overwritten) and reusing
  them gives the shipped bytes in 1,922 of 1,932 files of the test route; the rest differ
  only because the game wrote a record in full where a repeat was possible (for example a
  `cDeltaString` value `State` whose shape was still in the table, 4 to 8 records back). Both
  forms read the same, so the cause was not pursued.

## Open questions
- How does the game react to a truncated file or an unknown type?
- What does it do when both XML and binary forms of a file are present?
- Does it treat an element named `e` the same as an unnamed one?

## IDA references

| Function | Address | What is there |
|---|---|---|
| `cDeltaBinarySerializationStream::vf2` | `0x181111400` | Reads one record; the `C` case reads u8 and u32, calls the hook, then reads the next record. The array case reads the elements, `bool` as `!= 0` |
| `…::ReadStringRef` / `AddString` | `0x1811126c0` / `0x181112d70` | u16 index, 65535 = new string; 32-bit count, table grows by 4096 |
| `…::WriteStringRef` | `0x181112be0` | Writes the found index truncated to 16 bits |
| `…::ReadTypedValue` | `0x181112860` | Single values by type category (4 = `bool`) |
| `DeltaValue::SetFromInt` | `0x180722510` | Category 4 stores `value != 0` |
| `DeltaValue::GetAsInt` | `0x1807225f0` | Category 4 returns the raw byte, which `…::WriteTypedValue` (`0x181113050`) writes as it is |
| `cDeltaSerializationStream::OnSizeHint` | `0x1807294a0` | Calls a global pointer, null or `nullsub_96` (`0x1811359c0`, set at `0x181135828`) |
| `cDeltaSerializer::SaveObject` / `SaveDocument` | `0x18110e0d0` / `0x18110dfb0` | Calculate the hint, then write it through `vf15` (`0x1811122f0`) |
| `cDeltaSerializer::CalcSizeHint` | `0x18110fc60` | The sum described above; blobs through `cDeltaBlobOwner` |
| `cDeltaSerializer::LoadObjectFields` | `0x18110e6b0` | Reads an object's records up to its close; the close name check |
| `cDeltaSerializer::SkipObject` | `0x18110f460` | Skips an unknown object by depth |
| `cDeltaMetaDataRegistry::FindAlias` / `AddAlias` | `0x18071c3b0` / `0x18071c290` | Alternate type names; the only entry is added at `0x18078f61e` |
