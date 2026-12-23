# ADR-0191: Delivered forms

**Status:** accepted (2026-11-30) · **Spec:** MD-025, MD-030, RPT-016, RPT-027, RPT-028, FDEF-047, FDEF-048, FDEF-050 ·
**Builds on:** ADR-0066 (forms), ADR-0067 (report pages), ADR-0076 (plot frames as files)

## Context

Reports are filled forms (ADR-0066), and forms are master data drawn in the form editor (ADR-0075). The application
delivered symbols and plot frames, but no form. A new installation could therefore generate no report at all: a
report of a type whose project had chosen no form was refused, and there was no form to choose.

This showed when a small cabinet was built end to end (the pilot cabinet test): the schematic, the check run and
the PDF worked, the reports did not start.

## Decision

* **A starter set of forms is built in** (`form_starter::delivered`), as the delivered plot frames are
  (ADR-0076). One form each for the report types a first project needs:
  * table of contents;
  * parts list;
  * device tag list;
  * terminal diagram;
  * cable diagram;
  * connection list.

  Each is a static table on an A3 landscape sheet: its name, a row of column titles, one record per row. A text
  too long for its column is made smaller, not cut.
* **A report without a chosen form uses the delivered form of its type.** The form is copied into the project as
  any form a report uses (ADR-0066). The error "Choose a form for this report type" remains for the types that
  have no delivered form.
* **The forms are also files.** `forms_store::install_delivered` writes each delivered form the forms folder
  lacks, when the folder's forms are listed. There they are opened, edited and copied like any form; a file
  that exists, edited or not, is never overwritten. A delivered form whose file was removed is still found by
  name.
* **The lookup order** for a form by name is: the project's copy, the forms folder, the built-in form.
* **Connection ends are named by the engine, not by each form:**
  * a connection's `source` and `target` properties (in the property catalogue, not derived so far) read as
    its ends by name: the DT and the connection point (`-K1:A1`), a terminal by its designation in the strip
    (`-X1:3`). The navigators use the same naming (`connection::end_name`);
  * a terminal or plug diagram row hands each target the connection point its side reaches, as the slot of the
    target's indexed properties, so a form can show `-K1:2` from the target and the point's designation. A
    connection list or cable diagram row does the same for its source and target device;
  * a slot handed down by a row applies to indexed properties only. A property with one value reads the same
    at any slot. Before, a DT part or a terminal designation beside a connection point designation read as empty.

## Alternatives considered

* **Forms as files shipped beside the executable:** an installation step, and a project could not report where
  the files were missing. The plot frames went the other way for the same reason.
* **Dynamic forms with a header per strip or cable:** closer to what an experienced user expects, but each form
  type needs its own areas and the starter set is meant to be read and copied by someone drawing a first form.
  The strip or cable stands in a column instead. Forms of that kind can follow as further delivered forms.
* **A title page form:** a title page is a page with a plot frame, not a report type, so it has no form type.
  It belongs to the delivered plot frames.
* **Showing connection points through each form's own format alone:** a format reads one object, and the point a
  connection reaches at a target is not a property of the target. The row has to hand it down.

## Consequences

* A new project generates the six reports with no setting up; the pilot cabinet test does so and reads the
  results back.
* `forms_of_type` offers the delivered forms even before their files exist.
* The delivered forms are a compatibility surface: projects hold copies, so changing a delivered form changes new
  reports only, and existing projects follow through master data synchronization, as with symbols.
* The forms for the other report types came with ADR-0233.
