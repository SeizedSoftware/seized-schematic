# ADR-0270: The PLC generation dialog keeps its table

**Status:** accepted (2026-12-23) · **Spec:** PLC-025, PLC-043, PLC-050, PLC-054, PLC-055, API-055 (T14.19) ·
**Builds on:** ADR-0099 (PLC schematic generation)

## Context

One dialog is open at a time. *Generate PLC schematic* holds a table of macros, wiring macros and variable values that
can take an hour to fill in, so it offered nothing that opens another dialog. Its start pages had a name and no structure
identifiers, and all generated pages landed in the project's empty structure. A dialog opened again had forgotten the
wiring macros.

## Decision

* **A dialog can wait.** `AppState::waiting_dialog` holds the dialog that opened another over itself; it comes back when
  that one closes. *Properties (global)* uses it. On its return the generation dialog reads device tags and function texts
  again and drops the rows of deleted devices. The files and values the user entered stay.
* **A start page is a full page name.** Its structure identifiers are edited in a window of the generation dialog's own,
  since they are part of its state. The table shows full page names.
* **Wiring macros are found again.** Generation records per page which macro file it placed at which point, and that is
  the first source. A wiring macro placed by hand is found by its macro box, whose handle lies on the point or on the
  next grid point (PLC-050).
* **The interruption macro has a project setting,** which a new dialog starts with.
* **An import can start the generation** for the devices it created or updated.
* **`plcservice` writes the address overview** as the address space assignment (PLC-033), the CPU named in full or by
  station and name. A CPU the project does not have is an error instead of an empty file.

## Consequences

* A page record of an older project without the point and file is not read; its wiring macros are found by their macro
  boxes, if they have one.
