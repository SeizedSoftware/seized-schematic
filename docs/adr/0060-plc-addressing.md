# ADR-0060: PLC addressing

**Status:** accepted (2026-11-13) · **Spec:** PLC-017…019, PLC-021, PLC-022, PLC-024, PLC-025, PLC-056…060, PLC-062, NUM-023, PRJ-007, TRM-021,
TRM-029, CON-013 ·
**Builds on:** ADR-0040 (the PLC model), ADR-0038 (numbering formats)

## Context

A PLC address is an identifier followed by values that count. For example, `I4.0` is byte 4, bit 0 of the inputs.
PLC-056 defines the address format: counters and separators, in a notation such as
`[C<d,0,65535,0,G>].[C<d,0,7,0,O>]`.

The PLC-specific settings (PLC-058…060) are schemes. A scheme holds:
* identifiers, data types and increments per addressing type;
* the four formats (digital and analog, input and output);
* whether inputs and outputs share one address range.

Addressing (PLC-017…022) gives points addresses in three ways:
* on insertion;
* from the Address dialog, with a preview;
* card start addresses computed from data lengths.

## Decision

* **Formats** (`plc_address::Format`) are stored as their notation text, so a scheme reads like the spec writes it.
  * Number systems are octal, decimal and hexadecimal.
  * A counter's end must lie past its start.
  * Configuration values: none, station, rack, position, start address of the card, channel (letter `K`, ours),
    CPU.
  * `step` adds the increments from the rear. A counter past its end restarts at its start and carries into the
    one before it. The first counter is unbounded.
  * `read` parses an address back, so the next free address can be found.
* **Card-oriented addressing** (PLC-056), per kind of point, with the cards by DT:
  * If every card has a numeric configuration value, a card's first point jumps to that value when it lies ahead.
    Otherwise counting continues. This gives 25.0–25.3, 25.4–25.7, 26.0–26.3 for three cards that all start at 25.
  * Otherwise each card after the first moves the second-to-last counter on by one and restarts the last.
  * A single counter just keeps counting.
  * Within a card, points are ordered graphically, by channel, or by plug then designation (PLC-019).
* **What is addressed:**
  * Only active I/O points. Supply points are left out, and so are points flagged *do not include in addressing*,
    which keep their address.
  * A point and its counterparts that are selected together get one address (ADR-0040 identity).
  * Deactivated points of a channel take the channel's address (PLC-008).
* **Scheme rows** (PLC-059):
  * A row is chosen by kind of point and by the addressing width of the point's data type. INT, DINT and LINT
    count as WORD, DWORD and LWORD; REAL counts as a double word.
  * Without a data type, digital points use bits and analog points words.
  * The shipped *Default* scheme writes I/Q byte.bit addresses and IW/QW words by twos. Its byte counter takes the
    card's start address.
* **Separate ranges** (PLC-060): may be set only when the input and output formats agree. Uniqueness then compares
  addresses without their identifier (`range_key`).
* **Duplicates** (PLC-021): a proposal is marked when its CPU uses its address (`range_key`) more than once, among
  the proposals and the CPU's other active points. A point and its counterparts count once. Marked addresses may
  still be written.
* **Card start addresses** (PLC-022):
  * Cards are taken in rack-oriented order. Each card's start is the previous start plus its data length rounded up
    to whole bytes, separately for inputs and outputs.
  * A card with both writes its outputs as *Start address 2*.
* **Addressing on insertion** (PLC-018, NUM-023):
  * A new online numbering option, *PLC addresses*, is on by default.
  * A newly placed active point takes the address of an existing counterpart. Otherwise it takes the step after
    the highest address of its kind in its CPU, or else the format's first address (with the card's start).
  * The scheme is the CPU's own, else the project's (PRJ-007, a project setting), else *Default*.
* **App:**
  * *Address…* opens the Address dialog: CPU choice when the selection spans several, scheme, digital and analog
    start values with an example, sorting, *apply to entire CPU*. Its preview has editable new addresses, with
    duplicates in red.
  * *Start addresses…* opens a dialog with an editable preview.
  * *PLC-specific settings…* opens the scheme editor:
    * scheme toolbar: New, Copy, Save, Delete (the default stays);
    * the Addresses table;
    * the Address formats tab with the format editor: counters and separators added, edited, moved and deleted,
      with a preview.
  * All three are in the Project data > PLC split button.

* **Symbolic addresses** (PLC-024, PLC-025, `plc_symbolic`):
  * *Target tracking* runs breadth-first from an input or output along its connections.
    * It ends at a sensor (from an input) or actuator (from an output) by the type of signal of the point reached.
      With *treat sensors and actuators equally* it ends at the first of either. An input reaching an actuator
      goes on through it.
    * Where a point's logic names a point in *target tracking (PLC) to*, tracking goes on from there; otherwise it
      goes on through every other point of the function.
    * Functions with continuing connection points (splicers, CON-013) end it.
  * *Determined:* the target's DT (or, with no sensor or actuator, the last function reached), written in the
    scheme's symbolic format. With *use address if search is unsuccessful* an unconnected point takes its address.
    Overview points take their multi-line twin's. A point flagged *without sensor/actuator search* has none.
  * *Automatic:* the manual symbolic address, else the determined one. Both are derived properties; the point
    fields show the determined one beside an empty manual field.
  * The *Format of symbolic address* tab (PLC-062) is part of the scheme:
    * the structure blocks in order, each active or not, with a replaceable preceding sign;
    * then the device tag (always, with a replaceable sign), the plug and the connection point designation, each
      optional.
* **Connected PLC address** of terminals and pins (TRM-021, `[ext]`):
  * The manual one wins; otherwise a breadth-first search from the internal points first, then the external ones,
    on through other terminals and pins. Jumpers are connections, so they are followed too.
  * A terminal or pin with a manual value stops the search there.
  * The terminal tab has the manual field, and the strip editor a *Connected PLC address* column (TRM-029).
* **Range checks** (PLC-017, `range_messages`):
  * A card occupies `start .. start + ⌈length / 8⌉` bytes per direction.
  * A point whose address byte (the counter taking the card's start address) lies outside its card's range is
    reported, and so are two cards of one CPU with overlapping ranges.
  * The project check shows them with Phase 5.
* **Project PLC settings** (PLC-025): *use address if unsuccessful*, *treat sensors and actuators equally*, the
  project scheme and (ADR-0040) extended adoption are project settings. The import identifier and the rack layout
  macro belong to the AutomationML import and macros (Phases 9 and 6).

## Alternatives considered

* *Formats as structured TOML instead of the notation:* the notation is what the spec, and the users who know it,
  write. It is also short enough to read inside a scheme.
* *Addressing on insertion inside `component::place`:* it needs the settings (the scheme and the option), which core
  placement does not have. The app's insertion path adds it.

## Consequences

* T4.25: the assignment list, its formats, and re-addressing from it (PLC-020).
* Phase 5: the project check showing the range checks. Phase 6: addressing on macro insertion and copies.
  Phase 9: subdevices (PLC-023), UDT symbolic addresses and imported ones.
