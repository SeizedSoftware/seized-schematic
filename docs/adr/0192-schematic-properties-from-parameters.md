# ADR-0192: Schematic properties, identifiers and structure from configurator parameters

**Status:** accepted (2026-11-30) · **Spec:** ECM-039 to ECM-042, ECM-047, ECM-049, ECA-037, ECA-039, ECA-046
(T11.32) · **Builds on:** ADR-0175 (schematic generation), ADR-0180 (discipline structures), ADR-0026 (structure
identifiers), ADR-0018 (device tags)

## Context

A generated schematic is more than pages and fragments: the project's properties (supplementary fields, revision
entries), the structure identifiers of pages and devices and the order of those identifiers come from the
configuration. The spec drives all of them through parameters whose names the model variables give, and addresses
project properties by the schematic engine's numeric property identifiers.

Formulas of schematic components navigate the discipline structure (`dc`, `droot`), which, as for text
disciplines, is arranged at generation and not stored in the model.

## Decision

* **Properties by key, not by number.** This application identifies properties by their keys
  (`supplementary_field`, `project_description`), not by numbers. A parameter on the schematic component named
  the property prefix (`Prop_` by default) followed by a project property's key sets that property in the
  generated project: a String sets the property; a List sets slots 1, 2, … in order; a Map from Integer index to
  value sets those slots. The supplementary fields also come from a Map parameter whose name the preferences give
  (`SupplementaryFields`), which wins over `Prop_supplementary_field` when both are set.
* **Structure identifiers by parameter.** The preferences name a parameter per identifier block (function
  designation, location, installation site, functional assignment, document kind, user-defined structure) and per
  device identifier part (code, i.e. the letters, prefix digits, counter). A page component's parameters set its
  generated pages' blocks; a fragment's parameters set the blocks of the functions its window macro places, the
  device identifier being composed of prefix, code and counter (a part not given keeps the macro's).
* **Identifier order by list.** The preferences name a parameter per block whose value, on the schematic
  component, is a list of identifiers or of pairs (identifier, description); descriptions may be localized
  (`de_DE@Text;en_US@Text;`). The listed identifiers are registered in the generated project in that order before
  any page is placed, so identifiers the pages bring are appended after them.
* **The schematic discipline structure is derived**, as for text disciplines (ADR-0180): the schematic component
  is the root, pages below it, each page's fragments below it in socket order. Formulas giving placeholder values
  are evaluated with that structure, so `droot.$Voltage` reads a constant of the schematic and `dc` is a fragment's
  page. Socket, plug and sort values are evaluated before (ECA-037: in the mechatronic structure). The structure
  type moves to `config_discipline` and serves both disciplines.
* **A schematic, page or fragment class needs a resource unless it is abstract** (ECM-039); the component editor
  refuses to save one without. A chapter is a system type without resource; pages are not yet numbered by
  chapter.
* **The default comment is displayed, not stored** (ECA-037): an empty comment shows it, an edited one never
  changes with it.
* **The generated project's name** may come from a parameter of the schematic component whose name the
  preferences give (`InstanceName`), when the generation is not given one.

## Consequences

* Project properties that have no key in the property catalog cannot be set; every property the catalog defines
  can, including those the dialogs do not offer.
* Templates do not yet offer their page-structure configuration as parameters: a schematic component declares the
  structure parameters it needs, and pages test them with `dc.parameter('Location').isNull()`.
* Re-generating with another order list re-registers the identifiers; the empty project's order is the list's.

## Amendment 2026-12-24: chapters, page properties, partial orders (T14.26)

* **Chapters number their pages** (ADR-0175 as amended today).
* **A template offers its page structure.** Synchronizing a schematic class with a project template offers a parameter
  for each identifier block its page structure uses, so `dc.parameter('Location').isNull()` has something to test.
* **Orders are merged.** Listed identifiers the template already has are brought into the list's order at the places
  they hold; the others keep theirs, and new ones follow the one listed before them.
* **Generated names are checked** by the project's rules for identifiers, before the page is inserted.
* **Page components set page properties** the way the schematic sets project properties. A user-defined property is
  found by its key or by the name its users see. A parameter of type `PropertyMap` gives any of them by key.
* **The names of all these parameters are model variables** (ADR-0292).
