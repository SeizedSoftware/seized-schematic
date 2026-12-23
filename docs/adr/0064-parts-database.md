# ADR-0064: The parts database

**Status:** accepted (2026-11-13) · **Spec:** PART-001, PART-002, PART-011, PART-012, FDEF-058…076, FDEF-099…103 ·
**Builds on:** ADR-0001 (project storage, the generic object store), ADR-0002 (the property registry), ADR-0018
(functions and devices)

## Context

Parts carry the commercial and technical data of the things a schematic places: part number, variant, manufacturer,
prices, ratings, macros, function templates, accessories. There are two levels (PART-001):
* a **central parts database** the company maintains;
* a **project-local copy** holding exactly the parts a project uses, so a project works without the central database.

Central changes reach a project only through an explicit synchronization. The property model already defines the
parts' properties: 847 `part.*` keys in the catalogue (generated from the property-model spec), the `parts_db.*`
keys of a database, and the classes of accessory lists, function templates and addresses. FDEF-058…076 describe the
same properties in the exchange format.

## Decision

* **One storage model for both levels: the generic object store** (ADR-0001). A parts database is a `Document`:
  * a root of class `parts_database`;
  * under it, one object per part variant (class `part`), address records (manufacturers, suppliers, customers),
    accessory lists and the product group lists.

  Its values are `Value`s checked against the property registry, as in projects. Searching, filtering, undo
  (`Session`), copying and the property UI work for parts without new machinery.
* **The central database is a separate SQLite file** (`.spdb`), in the same schema as a project database. Its
  location is a user setting chosen in the database source dialog (PART-002). It is opened only while parts are
  edited or selected, never kept inside a project. The SQL Server store (PART-003) and the cloud store come later
  behind the same `PartsStore` trait.
* **The project-local copy lives in the project document**, under a `parts_database` object of the project root, one
  `part` object per used variant. It is saved, backed up and undone with the project. Functions and other part
  carriers reference a part only by `(part number, variant)` (ADR-0065). Placing a part ten times stores it once.
* **Identity:**
  * the part number, trimmed and cut to its first 96 characters, plus a variant of at most 3 characters (empty for
    none);
  * unique per database, checked in the core on every save (`parts::check`), not by a database index, because the
    project-local copy needs the same check;
  * addresses identified by their unique short name.
* **Part-level and variant-level properties.** Each variant is a full `part` object. The properties the spec marks
  as part level (the General level, ERP/PDM numbers, record type, addresses, product grouping) are written to every
  variant of the part on save (`parts::propagate`). Variant-only properties (FDEF-068…076) stay per variant.
  Reading a part never has to merge two objects.
* **The rules are kept by the session.** A `Session` can carry `Rules` (`with_rules`): on every edit they derive
  further changes (propagation to the variants) and check the result (`parts::check`). A refused edit is rolled back
  before anything reaches the file, and undo and redo replay the stored steps without running the rules again. Every
  path that writes parts gets the checks: the parts editor, import and synchronization.
* **ERP/PDM numbers** 1–10 are unique per number slot across parts; one part may repeat a value across its slots.
  This is checked with identity, on save and on import.
* **Units:** stored in base units (mm, kg; ADR-0002 quantities). The database's unit system and its two currencies
  are `parts_db.*` properties of its root and apply to exchange only.
* **Synchronization** (T5.11) copies `part` objects between the two documents by identity. The project side records
  which central database and when.

## Alternatives considered

* **A dedicated relational schema** (parts, variants, prices, … tables): faster to query by column. But it would
  duplicate the 847 catalogued properties in SQL, need its own migrations, and give the project-local copy a second
  model. The EAV store's indexes on `(key, value)` serve the parts editor's filters. A typed side table can be added
  if measurements show a need (ADR-0001).
* **Parts as master data files like symbols**: no transactions, no search, no undo; the spec's database operations
  (optimize, ERP uniqueness, synchronization) assume a database.
* **One object per part with variants as child objects**: mirrors the spec's tree. But every reader would then merge
  part-level and variant-level values. Writing part-level values to all variants on save keeps reads simple, and
  saves are rare.

## Consequences

* The parts editor (T5.2) is a navigator-and-properties window over a second open `Session`.
* Part selection (T5.7) copies the chosen variant from the central `Session` into the project's.
* Opening a central database with many thousands of parts loads it into memory, as a project does. If measurements
  with large databases demand it, lazy loading of part objects comes then (ADR-0001 notes the same for projects).
