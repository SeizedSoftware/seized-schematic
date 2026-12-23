# ADR-0029: Symbol library properties, exchange files and scaling

**Status:** accepted (2026-11-05) · **Spec:** MD-015, MD-016, MD-022

## Context

A symbol library is a folder `<Name>.oplsym/` holding `library.toml` and one `<number>.toml` per symbol (ADR-0018).
`library.toml` holds a description and the read-only flag. MD-015 and MD-016 add:

* creating, opening, closing and reorganising libraries;
* a properties dialog: editable description and version, plus read-only creator, number of symbols and creation
  date, with the company and user stored at creation;
* importing and exporting a library through an exchange file;
* a copy-and-scale function: a source library and its grid, a target library and grid, and "free texts and property
  placements" either 1:1 or scaled by an integer factor, optionally rounded to standard units (mm or inch).
  Acceptance: scaling a 4 mm library to 2 mm with text factor 2 doubles the text placements.

MD-022 adds importing and exporting single symbols, one file per symbol.

## Decision

* **`library.toml` gains properties.** `LibraryInfo` adds `version`, `creator` (the user's name),
  `company` (the `company.name` setting), `created` (Unix seconds) and `grid_mm`, the grid symbols are drawn on
  (default 4 mm, the delivered library's). They are filled when a library is created. The number of symbols is
  counted, never stored. Description and version are editable; the others are read-only.
* **A library exchange file is one TOML file**, `<Name>.oplsymx`: the library's `name`, its `info` table, and a
  `symbol` array in the format of the symbol files. Exporting writes it. Importing reads it into a new library
  folder under a chosen name, refusing a name that exists, and validates every symbol as loading does.
* **A symbol exchange file is a symbol file**, `<library>_<number>.oplsym.toml`, carrying all variants and
  arrangements. Importing reads one into an open library: the number defaults to the next free one and the name to
  the original's, or "<name> (copy)" when taken (as copying does). It is then written as that library's symbol file.
* **Reorganise does nothing.** Folders hold no deleted data to compact, so the command is not offered.
* **Copy-and-scale makes a new library.** Geometry (shapes and connection points) scales by target grid ÷ source
  grid about each symbol's insertion point. Free texts and property placements either keep
  their positions and sizes (1:1) or have both multiplied by the integer text factor. Rounding snaps their scaled
  positions to whole millimetres, or to tenths of an inch (2.54 mm). The target library takes the target grid and
  the source's other properties, with a new creation stamp. It must not exist yet.

## Consequences

* Exchange files are plain text and diff well. Neither format depends on folder layout, so either can be emailed or
  versioned.
* Opening a library for editing and closing it are the symbol editor's Open symbol and Close symbol editor
  (ADR-0027). There is no separate open-library state.
* The symbol overview report of MD-016 belongs with reports and is not part of this decision.
