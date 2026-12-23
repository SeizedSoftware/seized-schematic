# ADR-0002: Property system

**Status:** accepted (2026-11-04) · **Spec:** PRPA, PRPB, PRPC (conventions), FDEF, EDT (user-defined properties), UI-021, UI-035, UI-050

## Context
Almost everything in OpenPlan (dialogs, navigator columns, filters, reports, forms, labeling export, scripting) works
on named, typed properties of objects. The spec catalogs about 3,500 properties across about 100 object classes, with
value types, unit groups, indexed (numbered) slots, multilingual text and read-only/computed flags.

## Decision
* **Registry.** A static `PropertyRegistry` holds one `PropertyDef` per (object class, key):
  `key` (lower_snake_case), `class`, `ValueType`, `UnitGroup`, `slots` (none / N / open-ended), `read_only`,
  `display_name` (localizable). The registry is **generated** from the spec tables (PRPA/PRPB/PRPC) by a tool in
  `tools/` into `crates/seized-core/props/*.toml`, which is checked in and loaded at startup. User-defined properties
  are added to the registry at runtime from project settings.
* **Values.** `enum Value { Text, MlText(BTreeMap<Lang, String>), Int(i64), Dec(f64), Bool, Quantity { value, unit },
  Coord(f64 /* mm */), DateTime }`. Quantities are stored in the group's base unit and formatted per user display
  units (UI-050).
* **Bags.** Every object carries a `PropertyBag: BTreeMap<(PropKey, Slot), Value>`. `set` validates type, slot range
  and read-only status; computed properties are provided by per-class resolvers, not stored.
* **Multilingual text** falls back: requested language, then project source language, then first available.
* **Identity of keys** in the database and file formats is the string key (`page.description`), never a number.

## Consequences
* One generic property editor (grid/dialog) serves all object classes. Columns, filters and report placeholders all
  resolve through the same registry.
* The generated catalog's "meaning" texts are generic (see spec KNOWN-GAPS §4) and get improved as each class is implemented.
