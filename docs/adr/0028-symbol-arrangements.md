# ADR-0028: Property arrangements on symbols

**Status:** accepted (2026-11-05) · **Spec:** MD-021, DEV-040

## Context

MD-021 lets the symbol editor define more than one set of placed properties per symbol variant. Each set is a
named *arrangement* stored on the symbol. In the editor:

* an arrangement chooser picks the set shown, and its name shows with the symbol;
* each variant may set a default arrangement, also through a symbol property;
* a dialog creates and deletes arrangements.

Projects already have named arrangements of their own (ADR-0019). Those are objects under the project root, bound
to one symbol variant and referenced by name from components. Their "Default setting" is the variant's
placeholders (`Variant::texts`). ADR-0019 left the predefined arrangements stored on symbols to the symbol editor.

The symbol editor edits a variant as a page of an editing project (ADR-0027). Its placed properties are
`symbol_placeholder` elements on that page, and saving reads them back into `Variant::texts`.

## Decision

* **A symbol holds named placeholder sets.** `Symbol::arrangements` lists `SymbolArrangement { name, variant,
  texts }`, with names unique per variant. The variant's own `texts` stay the unnamed base set, which the
  reserved name "Default setting" stands for. `Symbol::default_arrangements` maps a variant to the arrangement used
  as its placeholders. `Symbol::placeholders(variant)` returns that arrangement's texts, or the variant's own when
  none is set. Validation rejects empty, reserved or duplicate names and defaults naming no arrangement.
  Deriving a variant derives its arrangements too.
* **Components see the default and can choose the others.** `component::arrangements` takes the "Default setting"
  from `Symbol::placeholders`, so a variant's default arrangement is what new components show unless the project
  chooses otherwise (ADR-0019 order unchanged). The symbol's arrangements of the variant are offered by name beside
  the project's named ones, marked as the symbol's. A component references one the way it references a project
  arrangement (`property_arrangement_name`). A project arrangement of the same name shadows the symbol's.
* **The editor page shows one set.** A variant page's `symbol_arrangement` property names the set its placeholder
  elements show; empty means the base set. Switching sets is one undoable step:
  1. The current set goes into the project's copy of the symbol.
  2. The page's placeholder elements are replaced by the chosen set's.
  3. The property changes.

  `symbol_page::symbol_of` puts the page's placeholders back into the named set, taking the base set from the
  copy. Saving therefore writes every set, whichever is shown. Creating an arrangement copies the shown set or
  starts empty, then shows it. Deleting one shows the base set first if it was shown, and drops it as a default.

## Consequences

* Arrangements travel with the symbol file and its project copy, with no store or format of their own.
* A symbol's arrangements are not project objects: they are not listed, counted or removed by the project's
  arrangement management (DEV-041), and they change when the library's symbol does.
* Display attributes of placed properties follow the placed-property layers (MD-021). Arrangements on symbols hold
  positions, alignment and angle only, like the base set.
