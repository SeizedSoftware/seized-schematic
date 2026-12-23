# ADR-0103: Property arrangements of placeholder objects, exchanged and carried

**Status:** accepted (2026-11-18) · **Spec:** DEV-053 *(rest)*, DEV-054 *(rest)*, DEV-040 *(rest)*, DEV-041 *(rest)*
(T6.38) · **Builds on:** ADR-0019 (property arrangements), ADR-0028 (symbol arrangements), ADR-0086 (macros),
ADR-0088 (placeholder objects)

## Context

The Display tab is available for functions and for placeholder objects (DEV-053). A placeholder object has to show
its properties the way a component does: placed, formatted and docked, by an arrangement of its own or a named one.
Named arrangements are saved, exported to an arrangement container file, imported, and carried into other projects
with what uses them (DEV-040, DEV-041).

What exists:

* A placeholder object is drawn as an anchor with its name beside it, at a fixed place (ADR-0088).
* A named arrangement (`property_arrangement` under the project root) is bound to a symbol variant: library,
  number and variant. `component::arrangements` picks what a component shows:
  * the component's own arrangement;
  * else the named one it references, the project's or the symbol's (ADR-0028);
  * else the variant's default;
  * else the variant's placeholders.
* The scene turns a component's placed properties into texts: values, units, languages, text and alignment boxes,
  docking, leader lines, QR codes and images.
* Named arrangements are never exported. A macro or page copy referencing one by name loses it in another project,
  which falls back to the default.

## Decision

* **Placeholder objects are an arrangement subject of their own.** They have no symbol, so they are given a fixed
  binding: library `<placeholder object>`, number 0, variant A (`placeholder::arrangement_subject`). Named
  arrangements bound to it are saved, defaulted, listed, counted, removed and exchanged by the existing code
  unchanged.
  * Their "Default setting" is what ADR-0088 drew: the name at 2 mm right and 1 mm down, middle left, 2.5 mm high.
  * The choice logic of `component::arrangements` moves into `component::resolve`. It takes the subject, its
    default setting and its predefined arrangements, and both classes call it.
* **One drawing path for placed properties.** The component's placed-property loop in the scene becomes a function
  that takes the object, its origin and the arrangement. Components and placeholder objects both call it, so a
  placeholder's texts follow every DEV-054 option. A placeholder's properties are its own (name, description, last
  value set): there are no connection points and no contact image.
* **The Display tab of the placeholder dialog** is the component's tab (`arrangement_ui::tab_ui`) with no
  connection points. It can save a named arrangement.
* **Exchange (DEV-041 Export).** An arrangement container (`.sscharr`, TOML) holds named arrangements, each with its
  subject, displayed name, default flags and placed properties.
  * Export writes the checked arrangements of the configuration dialog.
  * Import adds them. One whose name exists for the same subject replaces it, as saving would; one whose name exists
    for another subject is refused with a message.
* **Carried between projects.** A window or symbol macro stores, beside its elements, the named arrangements they
  reference (the same TOML) in its variant. On insertion, any of them the target project lacks is created first, so
  the inserted objects show what they showed in the source project. An existing one of the name is kept: the target
  project's arrangement wins, as with symbol libraries (DEV-019).

## Consequences

* A placeholder object no longer has a hard-coded look: projects without arrangements show the same name text as
  before, through the default setting.
* Every arrangement feature reaches placeholder objects at once, and any later one will too.
* Macros saved before this carry no arrangements; inserting them behaves as before.
