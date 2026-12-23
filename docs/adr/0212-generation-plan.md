# ADR-0212: Generation from a generator library

**Status:** accepted (2026-12-02) · **Spec:** BLD-023, BLD-024 (T12.6) · **Builds on:** ADR-0210, ADR-0211,
ADR-0088 (placeholder objects and value sets), ADR-0099 (unattended insertion, one step per run)

## Context

A User generates project documentation from a configurator of a published library: they answer the questionnaire
(variable values, macros ticked or unticked, structure identifiers per macro, instances of instantiable elements),
and the program inserts the macros the typicals name into the target project. The rules are formulas over the answers
(ADR-0211); inserting a macro, filling its placeholders and setting identifiers is the editor's business. Exchange
files (T12.7), scripts and layout spaces (T12.9) and the generation area (T12.10) come later and must build on the same
step.

## Decision

* **Answers are data** (`seized_core::bld_plan::Configuration`): per configurator element an include override and its
  instances, each with variable values and per-macro answers (include override, structure identifiers) keyed by the
  macro's path inside the element (`2`: macro 2 of a Macro Typical; `1/0`: macro 0 of the group's element 1). Only an
  instantiable element takes more than one instance, up to its maximum; answers are parsed by the variable's type and
  checked against its selection.
* **The questionnaire is a view of the answers** (`form`): per element its include tick-box when its status is a
  formula (a fixed element cannot be unticked and is not offered), one sub-form per instance with the variables asked
  (no fixed default, not bound by the element), visibility applied, optionally only the mandatory ones. An element with
  nothing to ask or tick is not shown. A variable whose default is a formula is asked, the default only proposing.
* **Generation first evaluates a plan, then applies it.** `plan` walks the configurator's included elements, each
  instance in order, down through groups to the macros generated, and yields per macro its file and variant, the
  placement with its numbers worked out (`bld_rules::Placement`), the structure identifiers (inherited row by row in a
  typical, the user's own over them), the ladder number with ladder logic, and the macro variable values. Values flow
  down: an element's variables come from its bindings evaluated in the container's scope, then the answers (top level
  only), then their defaults; a mandatory variable shown without a value refuses the whole plan, naming the instance.
  `ElementIndex` is the position at each level (the element in its container, the macro in its typical); the instance
  built-ins come from the configurator element's instance and carry down. The plan's messages list what was left out.
  Evaluating first keeps every rule error ahead of any change to the project and gives a golden summary to test.
* **Applying is one step.** `AppState::apply_generation_plan` runs unattended (ADR-0099), takes the project history's
  mark, and squashes everything into one undo step named Generate; an error rolls it all back. A page macro is pasted as
  new pages named as the next free ones; window and symbol macros go on the page the last page macro made, else the
  selected page. "From the macro" places a macro where its handle lay when it was saved: macro variants now record that
  origin (`macro.origin`). A sequential macro is placed, measured (the drawn items' boxes, texts estimated), and moved
  beside the box of the macro placed before it on that page. Placeholders the step brought get its values (hidden
  targets on the invisible layer, as configurator generation does), and the new pages, or the new functions of a
  window macro, its structure identifiers.
* **Undo puts back what was stored.** Replaying an undo or redo applies stored values unchecked, as rollbacks already
  did, so values stored in a tolerated form (plain text contents) come back; edits stay type-checked.
* **Scripts and agents generate through `generator.generate`** (store, library, version, configurator, answers as JSON:
  per element `true`/`false`, an object of values, or an array of them per instance) into the open project. The
  exchange files of T12.7 fill the same `Configuration`.

* **Exchange files fill the same answers (T12.7).** `seized_core::bld_exchange` reads an exchange (the values of
  the elements not instantiated, instance blocks per instantiable element, labels `display {name}`) into a
  `Configuration`, reporting every mismatch and importing the rest, and writes one back; `seized_io::bld_files` holds
  its XML and XLSX forms. `seized-schematic-cli generate` (`Engine::generate`) opens the target project, or creates it
  from the template (afresh with `--overwrite 1`), takes the configurator the file names and refuses a file with
  mismatches, as a headless run has nobody to see what was left out. The run keeps its whole history, so a failure takes
  it all back.

* **Layout spaces and scripts run once, after the macros (T12.9).** The plan carries a Layout Space or Script
  Typical once however many instances reach it. A layout step clones its 3D macro's items into a new layout space and
  lines up on each mounting rail the main functions of the definitions (or categories) assigned to it, ordered by device
  tag, from the rail's start at the X offset (Y on a vertical rail), the strips of different device tags the spacing
  apart, each a box of its part's dimensions centred across the rail through the 3D placement (`place_devices_3d`).
  Devices without part dimensions are named in the messages and left out. Scripts run last through the hook runner with
  their parameters and `ProjectName`; a failing script takes the whole run back.

## Alternatives considered

* **Inserting while evaluating.** One pass would interleave rule errors with half-made pages and leave nothing to
  compare but the project itself.
* **Placing sequential macros from stored geometry alone.** Macro variants store their objects, not their drawn
  extent; measuring what was placed reuses the page drawing every output uses.

## Consequences

* Macros saved before this change have no origin; "from the macro" places their handle at 0,0.
* The application has no ladder numbers yet; the plan carries them and the run reports that they were not applied.
* Nested instantiable elements generate once; only the configurator's elements are instantiated by the questionnaire.
* Choosing or creating the target project interactively is the generation area's (T12.10); the command line does it
  (T12.7).
