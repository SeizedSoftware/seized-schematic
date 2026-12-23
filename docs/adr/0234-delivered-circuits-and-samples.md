# ADR-0234: Delivered circuits, sample projects and template conversion

**Status:** accepted (2026-12-23) · **Spec:** PRJ-004, MD-007, AUTO-025, GED-087 to GED-090, FLU-032 (T14.7) ·
**Builds on:** ADR-0013 (basic projects), ADR-0232, ADR-0233

## Context

A new installation had no macros, no parts and no basic project. Binary example files in the repository could not be
reviewed, and would fall behind the file formats.

## Decision

* **Circuits are data.** `content/circuits.toml` describes each by its symbols, junctions, interruption points,
  infeeds, definition lines and graphics; `content/samples.toml` puts them on the pages of three sample projects (IEC
  structure, sequential numbering, GOST); `content/parts.toml` holds generic parts without manufacturers' data.
* **They are drawn, not shipped.** `delivered_content` runs an application state of its own in a temporary folder,
  places everything through the functions of the editor's commands, and saves macros and basic projects as a user
  would. So the files always have the current format, and the test that runs the project check over the samples tests
  what a user gets.
* **When.** On the first start of a version, in the background, since it takes some seconds; or by the command
  "Install examples" (`master.install_examples`). An automatic run (`/Auto`) installs nothing by itself. Only missing
  files are written. The sample parts become the parts database of a user who has none.
* **Where.** In the subfolder `Seized Schematic` of the macros folder and of the basic projects folder, which is the
  global template directory of PRJ-004; the company's own templates lie beside it. The page for new projects offers
  the samples in its list of basic projects.
* **Conversion of templates.** `ConvertTemplates` makes basic projects of one template or of every one below a folder.
  This program has no older template format of its own, so the templates are those a user can have: a project kept as
  a template, a backup, and a basic project of an older database schema, which cannot create projects until it is
  upgraded. `FileTypes` selects among them. Templates are read from copies and stay as they are; of an upgraded basic
  project the old file is kept as `<name>.schema<n>.bak`.

## Found on the way

A potential connection point was never connected: its symbol was read only for objects of the connection symbol class,
so the page had no connection point for it, and the potential it defines reached nothing (against ADR-0046). It is
now an open end like an interruption point, and the check for unconnected points (005001) does not report a point fed
by one.

## Consequences

* The starter library has no motor with six connection points, so there is no star-delta starter among the circuits.
* A delivered circuit that changes reaches a user who has its file only after the file is deleted.
* Templates of other programs are not converted.
