# ADR-0014: Plot frames v1 and path designations

**Status:** accepted (2026-11-05) · **Spec:** PAGE-024, PRJ-007, MD-025, MD-047 · **Superseded in part by:** the plot
frame editor (Phase 5, P5.7)

## Context
A plot frame gives a page its sheet size, its drawing border, its division into columns and rows (paths) with their
designations, and a title block whose texts show page and project properties. Projects choose a standard plot frame
for new pages (PRJ-007) and how paths are numbered: per page, through the project, or per structure identifier, with
options for logic pages only, reserving missing page numbers and subnumbers on subpages (PAGE-024). A changed option
must not renumber existing pages until "Update path designations" is run (PRJ-007).

Until now the editor drew one fixed A3 frame with columns 1 to 10 and the page name in a box, whatever the page's
plot frame property said.

Plot frames as files with their own editor are master data and come with forms in Phase 5 (MD-025, MD-046).

## Decision
* **Plot frames v1 are built in.** `seized_core::plot_frame` defines them as data: name, sheet size, columns and
  rows with numbering format (numbers, letters, none) and start value, and title-block fields, each a caption or the
  value of a page property, a project property, the full page name or the sheet number. "A3 landscape" (the default)
  and "A4 portrait" ship. A page's `plot_frame_name` picks one; an empty or unknown name gets the default, so pages
  of older projects keep the A3 sheet they had.
* **The frame decides the sheet.** A page's sheet size comes from its plot frame (times the page scale), so
  coordinates, fitting and output follow the frame.
* **Path designations are stored on the page** (`first_path`, `path_suffix`) and computed by one function over the
  pages in page order and the project's numbering settings. New pages get theirs when made; "Update path designations"
  rewrites them all. A page without them shows its frame's start value.
* **Drawing reads the frame**: the editor draws borders, column and row designations and the title block from the
  frame, with field values resolved like special texts (GED-009), so a changed property shows at once.

## Alternatives
* *Plot frame files now (TOML or the page format):* would fix a file format before the editor that writes it exists,
  and the editor (Phase 5) would have to live with it.
* *Path designations computed on the fly:* simpler, but a changed numbering option or a new page would renumber
  every page silently, which PRJ-007 rules out, and cross references (Phase 4) need stable designations.

## Consequences
* The Phase 5 editor turns the built-in definitions into files and adds "browse" to the standard plot frame choice;
  pages keep naming their frame.
* Cross references (Phase 4) address `page.column` from the stored designations.
