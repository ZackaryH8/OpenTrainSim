# Blueprint schema (`Temp/BlueprintSchema.XML`)

Status: draft (structure complete; editor defaults confirmed unused at load)

The game writes this file from its own type reflection. The Blueprint Editor
(`BlueprintEditor2.exe`, `Tools/x64/BlueprintEditor64.exe`) reads it to know every blueprint
class, its fields and how to edit them. Plain XML, UTF-8, about 615 KB for the build in
`tools/hook/src/game.rs`. It is generated, so it is not shipped: the copy examined is from a run
on 2026-12-23.

Use it for: the full field list of every blueprint class (431, against 87 seen in the
[census](blueprint-classes.md)), field types, enum value names, inheritance, units and editor
ranges.

**Its `Default` values are not what the game uses when a field is missing from a `.bin`.**
They are edit hints that exist only to be written into this file. See "Missing fields" below.
`Range` is likewise what the editor allows, not a limit the game enforces.

## Names

Class and type names use `-` where the game uses `::`, as SERZ XML does ([../serz.md](../serz.md)):
`EngineSimulation-cBrakeDistributorBlueprint` is `EngineSimulation::cBrakeDistributorBlueprint`
in a `.bin`. Field names match `.bin` element names exactly.

## Structure

```
Reflect
├─ Enum            131 enum types (top level)
│  ├─ EditHint*
│  └─ Item*        one per value
└─ Class           431 classes
   ├─ EditHint*    class hints (Inherits, Blueprint, …)
   └─ Group        "Default" (399) or "Advanced" (1); 400 in all
      ├─ Attribute  2,167 plain fields
      ├─ Enum       367 enum-typed fields
      └─ Indexed    271 fields holding child objects
```

Every element has `name`, `shortdesc` and `longdesc`; in this file every `shortdesc` and
`longdesc` is empty. `Group` has `description` (empty).

| Element | Attributes | Meaning |
|---|---|---|
| `Enum` (top level) | `name` | an enum type, e.g. `eSEASON`, `cSignalComponentBlueprint-eControlModes` |
| `Item` | `name`, `value` | one enum value by name. `value` is always empty: the file gives no numbers |
| `Class` | `name`, `abstract="true"` (40 classes) | a reflected class. Abstract ones are never a blueprint's own type |
| `Attribute` | `name`, `type`, `elements` | a field. `elements` is `1` throughout |
| `Enum` (in a group) | `name`, `type`, `elements` | a field whose `type` names a top-level `Enum` |
| `Indexed` | `name`, `type`, `elements` | a field holding child objects of class `type` |

A class lists **all** its fields, inherited ones included, in base-to-derived order:
`cControlContainerBlueprint-cInteriorMultiRefLever` repeats the eight fields of
`…-cInteriorLever` and adds `ControlReference`.

Field types seen most: `sFloat32` (855), `cDeltaString` (403), `sInt32` (85),
`iBlueprintLibrary-cAbsoluteBlueprintID` (83), `cPosOriBlueprint` (69), `bool` (49), `sUInt32` (47),
`sFloat64` (13); the rest name other classes (`cHcColour`, `cRVector3`, `kLoud-cSound`, …).
Booleans also appear as the enum type `eBoolean` (`eTrue`, `eFalse`).

## Edit hints

`EditHint` children, by `type`. Counts are over the whole file.

| `type` | On | Other attributes | Meaning |
|---|---|---|---|
| `Inherits:<class>` | class (859) | | one per class in the chain, base first, the class itself last |
| `Blueprint` | class (116) | | the class is a top-level blueprint (a `.bin` root) |
| `ShapeBlueprint`, `AudioControlBlueprint`, `PreviewBlueprint` | class | | editor categories |
| `EnumMember:<VALUE>` | class (9) | `name` | the `cMeta_e…` classes: friendly names for enum values |
| `Deprecated` | class, enum, field | | the editor hides it |
| `Default` | field, enum field (1,138) | `value` | editor's initial value (see the warning above) |
| `DefaultEx` | field (16) | `path`, `value` | the same for one member of a compound field (`FogColour` `Red` = `0.36`) |
| `Range` | field (514) | `minimum`, `maximum` | editor limits |
| `Units` | field (373) | `value` | unit of the stored number, as text |
| `Condition` | field (11) | `property`, `values` | shown only when another field has that value (`GMTOffset` when `HasSpecificTimeZone` is `eTrue`) |
| `FriendlyName` | field, enum (50) | `value` | display label |
| `Name` | field (26) | | the field is the object's name |
| `Owned`, `Reference`, `ReferenceTarget` | field, `Indexed` | | child object held here, a pointer to one, or a target pointers may name |
| `TextureFile`, `ShapeFile`, `AnimationFile`, `XSecFile`, `CSVFile`, `LuaScriptFile`, `AudioSampleFile`, `ProxyXMLFile` | field | | the string is a file path of that kind |
| `RelativeBlueprintID`, `RouteGUID`, `BPProvider`, `BPProduct`, `WangTileSet` | field | | other string kinds |

`Default` values are written as text: plain numbers (`110.0`, `8e+09`), numbers with a C `f`
suffix (`25.0f`, 28 cases), enum value names (`eTrue`, `StopGo`), strings (`Untitled`) or empty.

### Units

The `Units` text, as written (count): `psi` 75, `s` 49, `m` 35, `mph` 23, `psi/s` 23, `Lb/f` 18,
`Hg"` 16, `lb/h` 16, `%` 13, `hp` 12, `min` 11, `GALLONS(UK) PER HOUR` 10,
`INCHES_OF_MERCURY_PER_SECOND` 10, `mB` 7, `rad` 6, `rpm` 6, `A` 6, `mps` 5, `N` 5, `h` 4, `lb` 4,
`DEGREES` 3, `Hz` 2, `m/s` 2, `INCHES` 2, `C` 2, `ft³` 2, `mB/m`, `mm`, `NEWTONS/METRE`,
`NEWTON.SECONDS/METRE`, `km/h`, and one empty.

These say what unit the author is asked to enter. Whether the game converts on load is a separate
question for each subsystem spec. Example, `EngineSimulation-cBrakeDistributorBlueprint`: six
`sFloat32` fields, all in `psi` except `TrainPipeControlRatio`.

## Querying it

Read it from the user's install (`RailWorks/Temp/BlueprintSchema.XML`); never commit it or tables
copied wholesale from it. Any XML library works: find the `Class` by name, then its `Attribute`,
`Enum` and `Indexed` descendants and their `EditHint` children.

## IDA references

| Function | Address | What is there |
|---|---|---|
| `cBlueprintLibrary::vf8` | `0x18080d980` | makes `Temp`, builds the path `Temp\BlueprintSchema.XML`, calls the writer |
| `WriteReflectionSchemaXml` | `0x180834bd0` | opens the file and writes the `Reflect` tree |
| `WriteReflectionSchemaClassXml` | `0x180835c20` | one `Class` element, its groups and fields |
| `WriteReflectionSchemaInheritsXml` | `0x180836c50` | the `Inherits:` hints, base first |
| `WriteEditHintsXml` | `0x180837510` | walks a field's attribute list, writes only the edit hints |
| `cDefaultHint::vf1` | `0x1806e76c0` | writes `<EditHint type="Default" value=…>`; its only behaviour besides the destructor |
| `cDefaultSubPropertyHint::vf1` | `0x1806e7f70` | the `DefaultEx` hint (string at `0x18123d040`) |
| RTTI `iTypeEditHint` | `0x1816deca0` | base class of the edit hints; all attributes derive from `cDeltaAttribute` |
| `DeltaField_DiffersFromDefault` | `0x181110820` | save side: false when the value equals its `cDeltaDefaultValue<T>`, so the field is not written. The only code that reads those defaults |
| `EngineSimulation::cBrakeDistributorBlueprint::TypeInfo` | `0x180699680` | class descriptor at `0x1816173c0`: name, RTTI, factory at `+0x30`, field count at `+0x58`, field list at `+0x60` |
| `…::Create` | `0x1806bef50` | the factory: `operator new(0x18)`, nothing initialised |
| field records | `0x1815f8440` | `0x60` bytes each: type at `+0x08`, name `+0x10`, getter `+0x28`, setter `+0x30` (takes a double, stores a float), attribute list `+0x48` |
| `…::TrainPipeControlRatioHints` | `0x18068bf70` | builds that field's list: `cDefaultHint("2.03")`, `cRangeHint` |
| `cDeltaDefaultValue_bool_false` | `0x18074e150` | a serializer default, used by `InstanceVariants` (record at `0x181629c10`) |

## Missing fields

Confirmed in IDA for `EngineSimulation::cBrakeDistributorBlueprint` and
`EngineSimulation::cBrakeControlBlueprint`; the mechanism is shared by all reflected classes.

- Each field's record holds a getter, a setter and a list of attributes. The list mixes two kinds:
  **edit hints** (`cDefaultHint`, `cRangeHint`, `cUnitsHint`, …) and **serializer defaults**
  (`cDeltaDefaultValue<T>`, one class per value type).
- An edit hint's only behaviour is writing its `<EditHint>` element. `cDefaultHint` keeps its value
  as the text from the source (`"2.03"`). Nothing else in the game reads it: the schema writer is
  the only code that walks attribute lists for hints.
- A serializer default is read only when **saving**: a field whose value equals its
  `cDeltaDefaultValue` is left out of the file. Nothing reads it when loading. These defaults are
  not in the schema XML at all: the writer skips them.
- Loading creates the object with the class's factory, then calls the setter of each field present
  in the file. A missing field keeps whatever the constructor left there. Two cases:
  - **Field with no serializer default:** always written, so files made by the tools contain it.
    If a hand-made file leaves it out, its value is undefined. `cBrakeDistributorBlueprint`'s
    factory is a bare 24-byte `malloc` and `cBrakeControlBlueprint`'s constructor only zeroes the
    8 bytes at `+8`, so their float fields are uninitialised memory.
  - **Field with a serializer default:** can be missing from good files. Its value then comes
    from the constructor, which is expected to match the serializer default (not checked).

For a reimplementation: a missing field without a serializer default has no defined value to
copy, so the engine picks its own (state it in `DIFFERENCES.md` where it matters). Which fields carry
a serializer default can only be read from the game's code; the schema file does not say.

## Open questions

- Which fields carry a `cDeltaDefaultValue`, and with which values. `InstanceVariants` (`false`) is
  one. A scan of the field records (attribute-list slot, see IDA references) would list them all.
- Is every constructor's value the same as the field's serializer default? Checked for none yet.
- Enum numbers: `Item` gives no `value`. Listed order is probably declaration order, but that is
  not confirmed as the stored number.
- When is the file written: every launch, or only on some condition? The examined copy's time
  matches the last run.
