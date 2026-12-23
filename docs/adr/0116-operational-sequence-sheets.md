# ADR-0116: Operational sequence sheets and GRAFCET

**Status:** accepted (2026-11-19), changed by ADR-0257 (branches, following the source) and ADR-0258
(special symbols) · **Spec:** GED-087…090, RPT-015 (graphical functional diagram) · **Builds
on:** ADR-0007 (texts), ADR-0011 (groups), ADR-0022 (auxiliary functions), ADR-0067 (report records)

## Context

Operational sequence sheets give a plain overview of a process: text-based and symbol-based functional diagrams
(path-step diagrams after VDI 3260) and GRAFCET diagrams (DIN EN 60848). They are drawn on ordinary pages (the spec
recommends overview pages) with a form that divides the page into rows. Devices are placed *functionally*: a
device's property texts, and for symbol-based diagrams its symbol graphic, are placed in a row, grouped.

What exists:

* the representation type `Functional` (`function::Representation`), logical and so part of devices, reports and
  navigators, but never placed by any command;
* special texts (`text::Special`) that show a property of their page or the project as it is now (GED-009);
* groups of page elements (ADR-0011) and `component::to_graphic`, which turns a symbol variant into graphics;
* the indexed function property `state` (ten slots) and `function_text` in the catalogue.

## Decision

### The special symbol is a type, not a library symbol

The spec's special symbols carry no graphic; they only decide which property texts are placed and where. Seized
Schematic models them as a project setting rather than as symbols of a bundled library: the project setting
`project.sequence.special_symbol` chooses type 1 (text-based), 2 (symbol-based) or 3 (GRAFCET), and
`project.sequence.special_variant` the variant:

| Variant | Places |
|---|---|
| A, B | every text of the type |
| C | the device tag only |
| D | the variable (State 10) only |

Each type's texts sit in fixed columns from the row's insertion point (the top left of a table row), 3 mm below it
so they are centred in a 6 mm row on the 3 mm grid:

| Type | Columns (x from the insertion point) |
|---|---|
| 1 text-based | DT 0 mm · function text 24 mm · State 1 72 mm |
| 2 symbol-based | DT 0 mm · function text 24 mm; the symbol graphic at the position setting |
| 3 GRAFCET (variable table row) | variable (State 10) 0 mm · DT 24 mm · function text 48 mm |

A table of types is easier to reason about, test and keep compatible with the forms than empty symbols whose only
meaning would be hard-coded anyway. Custom special symbols for custom forms are therefore not possible (a
KNOWN-GAPS row).

### A functional placement

*Place functional* on function `f` at `p` creates, on the page, one group of:

1. **a functional function**: a copy of `f`'s identifying data (DT blocks, function definition) and its function text
   and states, of representation type `Functional`, never main (an auxiliary function, ADR-0022), without symbol and
   connection points. It belongs to `f`'s device, so it is reported and navigated with it, can be placed any number
   of times, and takes no part in connection logic (no points, so no auto-connect) or the duplicate-designation
   check (015005 skips functional functions explicitly, so a symbol-carrying variant later cannot change this);
2. **property texts**: special texts of a new kind, `function:<key>[#slot]`, showing that property of the functional
   function they name (`special_owner`); `device_tag` shows the displayed DT. The texts follow every change, as page
   and project special texts do;
3. **the symbol graphic** (type 2 with "functional placing with symbol graphic" on): `f`'s symbol variant as
   graphical elements, as *convert to graphic* makes them, scaled by `min(1, target width / width, target height /
   height)` about the variant's origin (reduced, never enlarged; a zero target is no limit) and moved to the
   insertion point plus the position setting.

The group is the unit the user moves and deletes.

### GRAFCET elements

Steps, transitions and actions are groups of graphics (frame or bar, and a text holding `*` as the placeholder for
the name, condition or action) carrying `grafcet_kind` and, for steps and transitions, `grafcet_follows`: the element
above them in the sequence. The commands keep the alternation (GED-088):

* a step follows a transition or nothing (the first step), a transition follows a step;
* *step with transition* places both, the transition after the step;
* an action belongs to a step (`grafcet_step`) and is outside the alternation.

`grafcet::follows_check` refuses any other order with a message naming the expected kind. Variants (initial step,
macro step, …) are a property of the element (`grafcet_variant`) drawn by the step's frame (double for an initial
step).

### Project settings (GED-090)

`project.sequence.*`: special symbol type and variant, "functional placing with symbol graphic", target width and
height (mm, zero means no limit) and the X/Y position of the graphic, on the settings page "Operational sequence
sheets".

### The graphical functional diagram report (RPT-015)

Report type `functional_diagram`, graphical behaviour: one record per device (its main function) with the device
tag, function text and the ten states, filled into the form's data rows like any record report (ADR-0067); several
blocks may exist. A text-based functional diagram is thus generated from the project's devices; symbol-based report
pages are a KNOWN-GAPS row.

## Consequences

* Functional placements are ordinary objects: undo, copy, delete and the device navigator need nothing new. The
  device navigator shows them with the existing functional icon.
* Forms for the two diagram kinds and the GRAFCET variable table header are not delivered; the columns above are
  what such forms must match.
* Placing with macro graphic, arrows, signal points and AND/OR helpers are KNOWN-GAPS rows.
