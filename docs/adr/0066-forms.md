# ADR-0066: Forms and the fill engine

**Status:** accepted (2026-11-13) · **Spec:** MD-025…028, MD-030, MD-049…051, MD-053, FDEF-047, GED-009, GED-010,
GED-043, GED-045, GED-047, GED-048, GED-055, DEV-054 · **Builds on:** ADR-0014 (plot frames), ADR-0027 (symbols as
master data), ADR-0031 (block formats), ADR-0067 (report pages)

## Context

A report page (parts list, terminal diagram, table of contents) is a *form* filled with the data of reported objects.

The form fixes:
* the graphics drawn on every page;
* the *placeholder texts*, each a data element (Part, Device, Part reference...) and one of its properties, formatted;
* the *special texts* (project and page properties);
* how records flow: rows and columns, the sign of the row height and column width giving the direction, static or
  dynamic areas.

Forms are master data files edited in an editor (T5.16) and used by report generation (T5.18…T5.25). Most of the
reporting spec is the form's semantics:
* summation;
* combining rows;
* suppressing identical texts;
* next forms;
* fitting texts into alignment boxes.

Those have to behave the same in every report type.

## Decision

* **A form is a typed value**, `form::Form`, serialized as TOML: one `<name>.sschform` file per form in the forms
  folder (`user.forms_dir`), like symbol libraries (ADR-0027). It holds:
  * the form type (the report type key of FDEF-047, which fixes the data elements a placeholder may name);
  * static or dynamic handling;
  * the orientation (by row or by column), the columns and rows, and the signed column width and row height;
  * the dynamic areas with their options;
  * the static graphics, as a symbol variant's shapes and labels;
  * the placeholder texts, special texts and next-form insertion points;
  * the "combine in a line" properties with their separators.
* **A placeholder's text is a block format** (ADR-0031) evaluated on its data element's object. Property, separator
  and calculation elements, the property format editor (MD-053) and the derived properties come for free.
* **Each placeholder also carries its own output options**, checked against its area on validation (MD-049: a
  subtotal in a data area is reset with a message):
  * summation mode, "add up in a row", "replace identical text";
  * the alignment box (width, height, remove breaks);
  * how it shows: text, image, QR code or hyperlink (GED-043, GED-045, GED-047).
* **The fill engine is a pure function** in the core: `form_fill::fill(form, records, options) -> Vec<FilledPage>`.
  * A record holds the objects of its data elements, already resolved by the report type. The engine never queries
    the project, so every report type and every test feeds it the same way.
  * It lays out headers, data headers, data, data footers and footers; it breaks pages at rows × row height; it runs
    the summations and carries; it combines lines and replaces identical texts.
  * It returns placed texts and lines in form coordinates.
  * Report generation (ADR-0067) turns filled pages into project pages.
* **Projects keep copies.** A form a report uses is stored in the project as a `form` object holding its TOML, so a
  project reports without the master data. Editing changes the master file (MD-025), and the project copy follows
  when the report is updated with "update forms", as symbol libraries do (T3.14).
* **Validation is part of the model.** `Form::check` reports and repairs:
  * duplicate areas (MD-028: the duplicate is ignored);
  * summations an area does not allow (MD-049);
  * placeholders naming data elements their form type does not offer (FDEF-047).

  The form editor shows its messages on closing.

## Alternatives considered

* **Forms as project pages with special objects**: the editor (MD-025) does open a form on a temporary page. But a
  page-based form would make the fill engine read graphics back from objects, and master forms would need a project
  to exist. A typed file keeps the engine pure; the temporary page is only an editing view (T5.16).
* **Placeholder texts with a bespoke property syntax**: block formats already express properties, separators,
  calculations and replacement tables, and their editor exists.
* **Filling inside each report type**: summation, combination and page breaks would be implemented once per report
  type, and they would diverge.

## Consequences

* T5.16 (form editor) edits a `Form` through a temporary page and writes the file back on close.
* T5.18 (report pages) resolves records per report type and stores the filled pages, with the form copy, in the
  project.
* Plot frames (T5.17) reuse the same placeholder and special text model for their title blocks.
