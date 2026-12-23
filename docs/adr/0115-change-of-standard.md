# ADR-0115: Change of standard

**Status:** accepted (2026-11-19) · **Spec:** TRN-031…034 (T7.38), TRN-035… (T7.39) · **Builds on:** ADR-0013
(projects and their files), ADR-0076 (plot frames), PRJ-003/PRJ-019 (basic projects and project copies)

## Context

The change of standard adapts a project to another country or standard. It never touches the source: it produces a
converted copy (TRN-031). The wizard's steps are Project, Rotation/flipping, Master data, Symbols, Structure and
Numbering. T7.38 covers the first three; T7.39 the symbol assignment, structure and numbering.

What exists:

* `basic_project::create_from` makes a project from a source package (objects with fresh ids, settings, carried
  files), as copy project (PRJ-019) uses it;
* plot frames are named on pages (`plot_frame_name`) and in the project setting `project.page.plot_frame`; forms on
  report blocks (`report.form`) and in report settings;
* component variants turn by 90° (`component::turned`), geometry by `Transform`.

## Decision

* **A pure conversion over a copy of the document.** `standard_change::convert(doc, basic, options)` changes a
  `Document` that is already a copy; the store reads the source exactly as copy project does, converts, and creates
  the target through `create_from`. The source's files are only read, so it stays byte-identical.
* **Project properties (TRN-032).** With "apply project properties from the source" off, the target's project object
  takes the basic project's project properties instead; user-defined properties (`user_defined_property_*`) and the
  project name stay the source's.
* **Rotation (TRN-033).** 0°, 90° counter-clockwise or 270° counter-clockwise.
  * Only schematic pages turn: multi-line, single-line and overview. Graphics, panel layout, fluid power, P&I, model
    view, pre-planning, topology, title and report pages never do.
  * A turned page's content turns about the drawing's centre, and the sheet becomes portrait (or back): a point `p`
    moves to `c' + R(p − c)`, `c` the sheet's centre, `c'` the centre of the turned sheet.
  * Graphical elements turn their geometry; components turn their insertion point and step their variant once per
    90° (`turned`), so the symbol's own drawing turns with it. Texts keep their angle plus the turn.
* **Master data replacement (TRN-034).** A table of what the project uses: plot frames (pages and the project setting)
  and forms (report blocks and report settings), each with an optional new name. An empty new name copies the item
  unchanged. Replacing renames every use; the replacement's definition is copied into the target from the master
  data folder when the app knows it. Symbol and function definition library rows are listed; their individual
  assignment is T7.39.
* **The wizard** is an app dialog collecting the three steps' data; Finish runs the conversion and opens the target.

## The remaining steps (T7.39; TRN-035…038)

* **Symbol assignment schemes (TRN-035, TRN-036).** A scheme names a source and a target library and lists rows:
  source symbol number and variant, target symbol number and variant. A row is checked against the libraries:
  * OK when both symbols exist, their function definitions are equal, the target has at least as many connection points
    and the source is no legacy symbol (number above 3000);
  * otherwise its status says why, and the conversion leaves such a component as it is.

  *Enter source symbols automatically* makes a row per source symbol and variant; *suggest matching target symbols*
  fills each empty target with the target library's symbol of the same function definition and enough points (the
  lowest number), keeping the variant. The target variant is the row's rotation: a component converted by a scheme
  takes it instead of being stepped by the rotation step.
* **Library substitution without individual assignment** keeps symbol numbers and variants and only names the target
  library.
* **The target libraries travel with the conversion**: the options carry them, and the converted document receives
  any it lacks, so converted components resolve.
* **The NFPA starter library** (`NFPA_Symbol`) is the IEC starter library's symbols under the same numbers and
  definitions, drawn for horizontal ladder rungs (each NFPA variant is the IEC variant turned by 90°), so the shipped
  IEC-to-NFPA scheme is the identity on numbers with variant A to A.
* **Structure (TRN-037)** chooses the page structure scheme the target uses: the conversion writes the project
  setting `project.structure.page_blocks`, so page identifiers follow it.
* **Numbering and stored assignments (TRN-038).** Renumbering devices uses the existing numbering with the chosen
  online format. Master data assignments and symbol schemes used in a run are stored as user settings
  (`user.standard_change.*`, JSON); the wizard starts from them, and deleting a stored row removes it for every
  later run.

## Consequences

* Only objects inside the plot frame's reporting range are copied (TRN-031): not done; listed in KNOWN-GAPS.
* Stored assignments are user settings, so they hold for every project of the user; a dialog of their own lists and
  deletes them rather than the generic settings tree, which would show raw JSON.
* The Structure step uses the user's page structure schemes; the basic project's own schemes, device-category
  schemes and the legacy "Superior" option are KNOWN-GAPS.
