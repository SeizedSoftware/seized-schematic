# ADR-0072: Parts exchange

**Status:** accepted (2026-11-14) · **Spec:** PART-036, FDEF-056, FDEF-057, FDEF-077, FDEF-078, FDEF-080…083,
FDEF-089…092, FDEF-095…098, SYS-008 (CSV) · **Builds on:** ADR-0064 (the parts database), ADR-0071 (accessories,
assemblies and modules), ADR-0032 (user-defined properties)

## Context

Parts move between databases as `parts-package` XML files (FDEF-056, FDEF-057):
* a `part` element per part, with `variant` children;
* row elements for free and user-defined properties, attributes, function templates, assembly and module members,
  and accessories;
* package-level records for accessory lists and placements, connection point patterns, addresses and property
  definitions.

Attribute names are the lower_snake_case keys of the spec's tables, and values follow its type conventions:
* a multilingual text is written as `lang=text;` pairs;
* a quantity is a number and a unit;
* a coordinate is in the package's length unit;
* an indexed key is written as `key-N`.

Import adds, updates or replaces, may rename source fields through a field assignment scheme, and must not
overwrite protected fields (PART-036). CSV files import through the same scheme (SYS-008). The AC wants 1,000
parts imported in under 2 s.

## Decision

* **The core converts between documents and an element tree** (`seized_core::parts_exchange::Element`: name,
  attributes, children), and `seized_store::parts_xml` reads and writes that tree as XML. The conversion is
  testable without files, and CSV produces the same tree.
* **Attributes are our keys without their class prefix.** Examples: `part.` on `part`, `func_tpl.` on
  `function-template`, `asm_item.` on assembly and module members. A short rename table per element covers the
  names the spec spells differently:
  * `device_tag` for `asm_item.dt`;
  * `name_accessory_list` for `acc_list.name`;
  * `function_definition_function_data` for `func_tpl.function_definition`.

  Value types come from the registry, so a new catalogue key exchanges without code. Unknown attributes and
  elements are skipped with a warning. Read-only keys are written and ignored on import.
* **Variants.** A part number's first variant (in variant order) is the `part` element. Each further variant is a
  `variant` child holding the attributes that differ from the first, plus its own rows. Importing a variant starts
  from the part's attributes.
* **Behaviours.** add new only, update existing only, update existing and add new, replace existing and add new.
  * Parts match by number and variant; records by name; addresses by short name and kind; property definitions by
    identifying name, which are only ever added.
  * Updating overwrites the file's properties except protected ones. Templates, accessories and positions are
    replaced unless protected. Free and user-defined properties and attributes are only added (PART-036).
* **A field assignment scheme** is a user scheme:
  * source attribute → target attribute (empty: ignored);
  * the protected keys;
  * the two protect flags (templates, accessories).

  It applies to part and variant attributes, from XML and from CSV alike.
* **The parts archive is the same XML** with referenced data included completely: sub-assemblies, accessories
  and their lists and placements, connection point patterns, addresses and the property definitions in use.
  Plain XML export writes the selected records, plus the property definitions their values need. The archive is
  not compressed: no requirement asks for it, and it would add a dependency.
* **Import is one undoable step** of inserts and property changes. New records are inserted whole. Inserts are not
  validated property by property; values are typed when decoded, and the database's rules check the records the
  step touches.

## Alternatives considered

* **Writing XML straight from objects:** CSV import would need a second path, and tests would need files.
* **A full attribute table per element, as in the spec:** about 1,000 entries to keep in step with the catalogue,
  for the same result as prefix stripping plus a few renames.
* **A zip container for archives:** a new dependency with no requirement behind it. It can be added if an
  exchange partner needs it.

## Consequences

* The VDMA 66413 import (T5.34), ECLASS (Phase 9) and external editing (Phase 6) build on the element tree.
* The catalogue holds the spec's two-currency prices (`×2`) as the keys `…_1` and `…_2`, not as slots, so they
  are written under those names rather than as `key-1` and `key-2`. They round-trip; aligning the catalogue with
  the spec's indexing is a catalogue change, not an exchange change.
* Elements of later tasks (keep-out areas, doors, panels, rails, safety values, drilling patterns) are skipped
  with a warning until their records exist.
