# ADR-0031: Block properties and derived property values

**Status:** accepted (2026-11-05) · **Spec:** EDT-048…053, UI-034 (tree formats)

## Context

A block property (`block_property[n]`, n = 1…100) is read-only text made from other properties by its format
(`block_property_format[n]`). The format is an ordered list of property elements and separators. Each property
element is reached through navigation levels (EDT-051) and has its own options: padding, hiding, replacement
texts and language (EDT-052). The spec wants the value "auto-updated on display/query with nested block
properties updated first" (EDT-048). A function without a format takes the symbol's format of the same index at
insertion, else the project's format for its kind of function (EDT-049).

The property catalogue already has the slots: `block_property` and `block_property_format` on functions and
pages; per-kind formats (`block_property_format_terminal`, `…_page`, …) and `block_property_replacement_text` on
the project. Some read-only properties were never filled: `dt_full`, `dt_displayed` and `page_name_full`.
Before this ADR every reader took stored values (`o.props.get`), and the displayed DT was computed separately in
the scene.

## Decision

* **Block properties are computed, never stored.** A block property is evaluated whenever it is shown or queried.
  A stored result could go stale with every edit anywhere: a DT, a page name, a structure identifier's
  description, a project format. Evaluation is cheap next to drawing the text.
* **One accessor for derived properties.** `derived::value(ctx, object, key, slot)` returns a stored value as
  stored. For a derived property it computes the value: block properties, the full DT, the displayed DT and the
  full page name. Everything that shows values reads through it: placed property texts, the property panel
  (which counts a derived property as filled when it computes), table editing and the device navigator's tree
  format. `derived::Context` carries the document, the display format, the DT completion settings, the page
  structure and an optional translator. It is built once per use, not stored.
* **Formats are TOML text** in the format property, like property arrangements (ADR-0018):
  `elements = [{kind = "property", key = "dt_full"}, {kind = "separator", text = " / "}]`. A property element
  holds its path of levels, key, slot and options. The comment (one, after everything, never output; EDT-053)
  and the local replacement table are fields of the format, not elements, so their single place is given by the
  type.
* **Levels available now:** main function, page, project, and the structure identifier a block uses (its
  description, PDAT-002). An unreachable level (an unplaced function's page) reads as empty, which is what
  "hide if empty" tests.
* **Resolution (EDT-049):** a format of the object's own wins. Otherwise a page takes the project's page format,
  and a function the project's format for its kind. The kind comes from the definition's report role (terminal,
  pin, PLC connection point, …) or else its discipline (mechanics, fluid, process, otherwise general devices).
  A format that does not parse gives an empty value rather than falling back, so a broken own format is visible.
* **Nesting** is evaluated depth-first through the same accessor, with a depth limit of 8. A format that uses
  itself ends there instead of running away.
* **Languages:** until the project's translation settings (TRN, later phase) define displayed languages 1–5, the
  displayed languages are the one shown. "All displayed languages" outputs that one language, "displayed
  language n > 1" is empty, and "language-neutral" outputs nothing for multilingual values. Yes/no values and
  value-list values are output as stored numbers (`1`/`0`). With "as text" they are names, translated by the
  app's bundled dialog catalogues, falling back to the alternative language when there are no dialogs in the
  chosen one.
* **One editor for every format.** The format editor edits a `BlockFormat` value and does not know where it is
  stored. Its caller writes the result to an object's or the project's format property, to the device navigator's
  tree format setting (UI-034), or to a symbol's formats in the symbol properties dialog. Separators are typed with
  `\t` and `\n` escapes. A tabulator is refused in block properties and allowed in tree formats (EDT-053).
* **Symbol formats** are `Symbol::block_formats` (index and format) in the symbol's data. Placing a symbol, or
  placing an unplaced function with it, copies those formats into the indices the function has none of
  (EDT-049: "applied at insertion"). Changing the symbol later does not touch placed components.
* **The device navigator's tree format** is a block format for functions, in the user setting that used to hold a
  comma-separated key list. An old key list does not parse and shows nothing until the format is made again.
* **Display:** placed block properties go on the new standard layer `OPENPLAN303` "Property placement.Block
  property", 2.5 mm text in its own colour (blue), so they are not taken for editable text.

## Consequences

* Find does not search block property values. They are read-only, so Replace could not change them; the format
  is what is found and changed.
* The other read-only properties of the catalogue (statistics, report data) remain unfilled until their features
  exist. Each joins `derived::is_derived` and `derived::value` then, not a reader of its own.
* T4.27 added the levels through connections: the connection at a function's connection point n and the
  function at its other end, a connection's source, target and cable, the superior device by DT, and the
  function's other representations. Connections, connection and potential definition points and interruption
  points have block properties and their project format groups. Levels through parts and the format groups
  for pipings, pre-planning and change tracking arrive with those objects (Phases 5 and 7). Form
  replacement tables and report placeholders arrive with reports (Phase 5). Macros carrying formats arrive with
  macros (Phase 6). The automatic function text needs path function texts (Phase 4).
