# ADR-0038: One numbering-format engine

**Status:** accepted (2026-11-10) · **Spec:** NUM-020…031, DEV-036, PAGE-019, PRJ-007 · **Used by:** T4.11 (online
device numbering), T4.12 (offline), T4.13 (connections), T4.14ff. (terminals, pins), T4.20 (cables), T4.22ff. (PLC data)

## Context

Device tags, connection designations, terminal and pin designations, cable designations and PLC data are all numbered
from formats built of the same elements: identifier, page, column, row, counter and separators, with minimum digits,
fillers, start values and alphanumeric counters (NUM-021, NUM-024). Several numbering runs must find "the next free
number" among existing values that the same format composed, and recognise a counter they did not write themselves.

## Decision

* **One engine, `numbering::Format`.**
  * A format is a list of elements:
    * `Identifier`;
    * `Page`, `Column` and `Row`, each with minimum digits and a filler;
    * `Counter`, with minimum digits, filler, start value, and optionally an alphabet that makes it alphanumeric;
    * `Separator(text)`.
  * A format also has two flags: *keep prefix* and *keep letter elements of the counter*.
  * `Format::check` enforces NUM-021. It needs an identifier and exactly one counter, as the last element. Separators
    go only between identifier and counter. Page, column or row between identifier and counter need minimum digits.
  * `Format::compose` writes a value. A middle part whose separator is a period, a minus or a structure sign is
    wrapped in round brackets (`-2F(.4.)3`). Values are stored with the brackets; displayed DTs leave them out
    through the existing "hide brackets" setting (DEV-059), the one NUM-021 means.
  * `Format::split` reads one back into its fixed part and its counter, so "the highest counter among values of the
    same fixed part" works on values written by hand too.
  * Formats are stored as TOML, so project settings, schemes and later numbering dialogs share them.
* **Next free counter** (NUM-020, NUM-028): the highest counter among existing values with the same fixed part, plus
  one, else the start value. Placed and unplaced functions both count. A device group whose format is not ticked
  gets the same counter (NUM-029: not advanced). The fixed part is composed for the parts at hand (identifier,
  page, column, row), so a padded page before a decimal counter is never mistaken for the counter.
* **Online numbering** (T4.11) lives in project settings:
  * the insertion mode for new devices (empty, number, number with "?");
  * the insertion mode for copies and macros (unchanged, number, number with "?", prompt), plus *number prefix*;
  * per device group (general, mechanical, cables, PLC, plugs, device boxes, terminal strips): whether it is numbered
    and its format;
  * *number nested components* (off: a component placed in a device box takes the box's DT);
  * the identifier set, and the project's connection point designation sets (NUM-030), which beat the function
    definitions'.
  * The project carries its own formats (PRJ-007). Named format schemes came with offline numbering (T4.12,
    ADR-0050).
* **Placement routes through `Completion`.** It carries the online numbering, so placing a symbol, creating a device
  box and Find new DT all propose through the engine. `device_tag::next_free` is gone.
* **Copies are numbered after the paste's refresh** (ADR-0022). The paste's then-stage knows each copy's new
  structure, so a copied K1 pasted into `=A2`, where K1 is free, stays K1, while one pasted next to its original
  becomes K2. Managed auxiliary functions follow their main function. *With prompt* asks once per paste in the
  insertion mode dialog. *Always use this insertion mode* makes the answer the project's mode.
* **The "?" flag** is part of the device identifier (`?K1`). It is shown as stored (`-?K1`) and can be renumbered
  later on its own (offline numbering, T4.12).
* **Identifiers come from the identifier set**: a project table from function definition to identifiers (several,
  the first the default; NUM-031). Without an entry, the symbol's letters are used, as now.
* **Preceding signs per device group** (NUM-025) replace the single project setting.

## Alternatives considered

* *One engine per numbering kind:* the elements and the next-free rule are the same; separate engines would drift
  (counter widths, brackets, alphanumeric alphabets).
* *Storing counters:* a stored "last counter" goes stale as soon as a device is renamed or deleted; scanning the
  existing values is exact and fast enough for the device counts measured in T4.9.

## Consequences

* T4.12–T4.13 and the terminal, cable and PLC tasks configure formats and call the same next-free rule.
* Remainders:
  * T4.12 (done, ADR-0050): named format schemes, and pasted pages' devices.
  * T4.14: the Designations tab (terminal and pin formats, sort codes, PE/N/SH).
  * T4.22: PLC addresses.
  * T4.27: the device navigator's proposal, and designation adoption.
  * T4.28: identifier subclasses.
  * Phase 5: parts priority and duplicate messages.
  * Phase 6: macros, and identifier schemes per standard.
  * Phase 7: fluid circuit numbers.
