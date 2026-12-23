# ADR-0088: Placeholder objects and value sets

**Status:** accepted (2026-11-16) · **Spec:** MAC-017…021, MAC-023, MAC-024 · **Builds on:** ADR-0007 (page
graphics), ADR-0086 (macros), ADR-0087 (macro boxes)

## Context

A macro is often the same circuit with different values: a motor starter for 5.5 kW and one for 11 kW differ only in
a few properties, such as a part number, a function text or a cross-section. A placeholder object binds such
properties of the objects around it to **variables**, written in the property value with angle brackets, for example
`-Q<Size>` or `<Power> kW`. It also holds **value sets**: named columns of values, one per variable. Assigning a
value set writes the values into the bound properties.

Placeholders travel inside macros and copies, so inserting a macro can offer its value sets straight away (MAC-024).
Same-named placeholders across a project are assigned together through the placeholder navigator (MAC-023). Project
and page properties may be bound as well.

## Decision

* **A placeholder object is a stored page element**, class `placeholder_object`. It is drawn as an anchor symbol at
  a point; its own layer makes it visible or hidden. Its data are properties:
  * name (identifying, not multilingual) and description (multilingual);
  * its **associated objects**, the ones it was made for or assigned later (MAC-020). They include objects whose
    properties are not bound;
  * the **assignments**: a list of (object, property key, slot, expression);
  * the **variables**: name and "modifiable" flag, in their order;
  * the **value sets**: name and one value per variable, in their order;
  * the name of the set last assigned.

  All except name and description are stored as TOML text in one property each, as macro boxes store their settings
  (ADR-0087). The object an assignment names is identified by id; the page and the project themselves can be named
  too (MAC-019).
* **Expressions are templates.** Literal text and `<Name>` tokens alternate; `<<` and `>>` stand for literal brackets.
  `<Name [w,m]>` wraps the value at width `w`, with `m` choosing the break mode. Variable names are letters, digits
  and `_`, starting with a letter or `_`. Parsing reports an unbalanced bracket or an invalid name as an error, and an
  expression that fails to parse is refused when it is entered. An expression without tokens is a fixed value.
* **Assigning a value set** evaluates every assignment with the set's values. Each result is parsed by its property's
  type (`props::parse_value`), and all results are written as one undoable step. A multilingual property gets the
  value in the project's source language. The name of the assigned set is stored on the placeholder.
* **User-defined sets.** When the user edits a modifiable value in the Assign value set dialog, the edited values are
  stored as a set named "user-defined <original>". Re-selecting the original removes that set.
* **Placeholders travel by id remapping.** Copying, pasting, saving a macro and inserting one all go through
  `copies()`. It remaps each placeholder's assignment ids to the copies, as it does for macro boxes. Assignments to
  objects that were not copied along drop out; the page and the project stay named.
* **Insertion offers the value sets.** When the user setting for window or page macros says so (MAC-024), inserting
  a macro that holds placeholders opens Assign value set for them. Parts data assignments (MAC-014) are applied when
  the device is inserted. A value set assigned afterwards skips the properties a parts data assignment filled in that
  same insertion, so the parts data win.
* **Navigator.** Placeholder objects are grouped by name. Assigning a set to a name node assigns it to every
  placeholder of that name that holds the set.

## Consequences

* The data model needs no new tables. Undo, copies, macro files and DXF export treat a placeholder like any other
  page element.
* A placeholder whose bound object is deleted keeps the assignment until the user deletes the object row. Values are
  only written to objects that exist.
* Expressions are re-parsed whenever a set is assigned. This is cheap, because assignments are few.
