# ADR-0232: The symbol catalogue

**Status:** accepted (2026-12-23) · **Spec:** DEV-016, DEV-017, MD-013, MD-019, FLU-041 (T14.7) · **Builds on:**
ADR-0019 (symbols as files), ADR-0029 (project symbols), ADR-0107 (single-line library)

## Context

The program knows 1,357 function definitions. The delivered libraries drew about fifty of them, so most functions
could be placed only after the user had drawn a symbol. A project carries whole copies of its libraries, and the
insert center reads them all, so one library with everything would make each new project large and slow.

## Decision

* **Two tiers.** The starter library (numbers 1 to 53, the same in IEC, NFPA, GOST and GB) stays the only one of its
  standard a new project gets. The rest are catalogue libraries the user adds: per standard `_terminals`,
  `_switching`, `_devices`, `_PLC` and `_single_line`, and Fluid_Symbol, PID_Symbol and PID_Symbol_50 (half size).
* **Symbols are drawn by code from the definition** (`symbol_starter/`): shared glyphs (contacts, drives, boxes,
  marks) in the hand of each standard, composed by what the definition's key and connection points say. Everything is
  our own drawing.
* **Numbers are recorded** in `content/symbol_numbers.toml`, which only grows: projects refer to symbols by number.
* **Every definition has a symbol or a reason.** `catalogue::without_symbol` gives the reason (a box, a definition
  line, a 3D placement and so on); a test fails for a definition with neither, or with both.
* **Libraries are drawn when asked for.** `symbol_store::available` lists the delivered names beside the files of
  the user's folder; `load_named` prefers the file. A delivered library is written to the folder when it is edited.
* **An upright text keeps its side when a variant turns** (`Alignment::moved`). The variants B to H are derived by
  turning A; the texts kept their anchor, so a device tag left of the symbol ran through it once turned. This holds
  for variants made in the symbol editor as well.

## Alternatives considered

* **One symbol file per definition in the repository.** Thousands of files to keep alike by hand for four standards.
* **One library per standard.** Every project would carry some 700 symbols it does not use.

## Consequences

* A definition added later needs a symbol or a reason before the tests pass, and gets the next free number.
* Projects keep their copies of the starter symbols; master data synchronization brings the corrected texts.
