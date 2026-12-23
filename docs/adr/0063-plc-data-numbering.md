# ADR-0063: PLC-data numbering and identifier subclasses

**Status:** accepted (2026-11-13) · **Spec:** NUM-038…042, NUM-032, DEV-043, NUM-022, NUM-035, TRM-034 ·
**Builds on:** ADR-0038 (numbering formats), ADR-0040 (the PLC model), ADR-0055 (numbering terminals),
ADR-0060 (PLC addressing)

## Context

Some standards (NFPA-like, GOST-like) want a DT or a terminal designation to show the PLC point it belongs to:
the terminal at input `E10.4` reads `104`, the sensor `-B104`. PLC-data numbering (`[ext]`) derives such
designations and DTs from the PLC connection points. Projects also want a catalogue of identifier subclasses
(`KF` under `K`, IEC 81346-2 style) to pick from when giving a DT.

## Decision

* **Schemes** (`plc_numbering::Scheme`, project setting, the numbering scheme store of ADR-0038) hold at most one
  format group per kind: terminals, pins, devices. A group has an **extent**:
  * *first target*: only the first function reached;
  * *net*: every end of the connections at the PLC point;
  * *up to the first sensor/actuator*: the path up to the first sensor (input) or actuator (output);
  * *up to each sensor/actuator*: the whole net, stopping at each.

  The search (`reach`) follows connections and, through a function, its other points (the adjacency of the
  symbolic address search, ADR-0060). It never passes another PLC point. A function flagged *continue beyond
  this function* does not stop it. The net extent passes through the kinds the scheme's **net extension**
  names (terminals, pins, device connection points) and through functions continuing the range.
* **Elements**:
  * a property of the PLC point;
  * a part of its address;
  * separators;
  * for devices only: the device's identifier letters and the page, column or row of the point or the target.

  Each value has minimum digits with a filler. An empty or zero value can be suppressed, taking the separator
  before or after it along.
* **Address parts** (`address_parts`): the address is read generically, not through the PLC scheme's format.
  The identifier is what comes before the first digit; the counters are the alphanumeric runs after it, taken
  from the last: bit, byte, card, device, bundle. The counters keep their digits as written. This reads the
  addresses of any scheme, also hand-written ones.
* **The run** (`propose`, `apply`):
  * It starts from the selected digital and analog inputs and outputs that do not *prevent* it.
  * Only terminals, pins and the devices of general functions are numbered. Not numbered: nested components
    (in a device box), graphical and external functions, PLC points.
  * A device is numbered once, its whole device renamed.
  * Overwrite modes: all, only those flagged *numbered using PLC data*, only those marked `?`.
  * Clashes (two terminals of one strip, two devices with one new value) are errors in the preview and are not
    applied.
  * *Mark* flags what changed.
* **Ordinary numbering** leaves flagged devices out of its range by default (NUM-035). Terminal numbering can
  leave flagged terminals as they are, counting them in place (TRM-034).
* **Identifier subclasses** (`subclass`): named schemes of tables in the online numbering settings, the chosen
  scheme the project's. Each row holds subclass, task, product examples and comment, all multilingual.
  * The displayed DT field's menu lists the subclasses of its identifier.
  * The selection jumps by subclass, then by text. A picked subclass gives a new DT through the same
    computation as *Find new DT* (`component_ui::new_dt`).
  * Optionally the subclass's task becomes a main function's text in all languages.

## Alternatives considered

* **Reading address parts through the PLC scheme's format** (`Format::read`): exact for addresses written in
  the format. But it fails on manual addresses, and on addresses of another CPU's scheme. The generic split
  gives the same counters for every format whose counters are separated, which is all formats in practice.
* **Numbering devices by their main function only**: the spec numbers the device a main function belongs to.
  Renaming the whole device keeps auxiliary functions with it, as offline numbering does (ADR-0050).

## Consequences

* The net extension names kinds of functions (terminals, pins, device connection points), not individual
  function definitions.
* The preview edits values in place. Its errors are recomputed only by a new run, as in offline numbering.
