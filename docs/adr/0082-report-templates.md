# ADR-0082: Report templates and project reports

**Status:** accepted (2026-11-14) · **Spec:** RPT-017, RPT-018, RPT-020, RPT-022, RPT-023, RPT-028, RPT-029, RPT-031, RPT-032, RPT-033, PRJ-013, PRJ-025, EDT-061 ·
**Builds on:** ADR-0067 (report pages), ADR-0077 (overview reports)

## Context

Reports were made one at a time through Select report. RPT-029 keeps a report's settings as a template, so it can
be generated again, and RPT-032 regenerates all of a project's reports in one step. Templates move between projects
as XML (RPT-031) and are project data (PRJ-013).

## Decision

* **A template is what a new report asks for** (`report_template::Template`): the report type, start page and its
  structure, a deviating form, the report settings (filter, sorting, page break, page description, cable parts,
  device level), and whether project reports include it. Its name is a running number per type, 0001 onwards.
  * It is a project object of class `report_template`, its settings as JSON. Templates therefore travel with the
    project's data (PRJ-013).
  * A second template of the same type and name is saved only after the user agrees to overwrite.
* **Creating a template.** In Select report, *Save as template* keeps the chosen settings. In the Reports dialog,
  *Template from block* reads the block's own settings (`Template::of_block`).
* **Blocks name their template** (`report.template`). The name is stamped on the generated blocks in the same commit,
  so generating a template again replaces exactly its own reports.
* **Generating** a template generates every template of its type (RPT-029), since they would otherwise overwrite
  each other. The reports of those templates are deleted first.
* **Generate project reports (RPT-032)**, a command and a dialog button:
  * every active template is generated;
  * every other live block is updated, including blocks of inactive templates and blocks of no template;
  * frozen blocks are left as they are;
  * tables of contents are updated last, and a table of contents template sorts last among the types, so it lists
    the pages made before it.
  * Blocks naming a template that is gone are returned, and the dialog offers to delete them.
* **Export and import (RPT-031).** XML with the settings as their JSON (`report_template_xml`). An imported template
  whose type and name the project already holds takes the next running number. The file dialog opens in the
  projects folder, as every other scheme export does; the app has no separate scheme directory.

* **Stable modification dates (RPT-032).** An update makes a block's pages anew. A new page whose content equals
  that of the page of its name it replaces takes over that page's creation and modification stamps. Content here
  means the page's properties apart from the stamps, plus its generated objects' classes and properties. So a
  filter on the modification date finds exactly the report pages that changed.
* **Updating on page open (RPT-032, EDT-061)** is a user setting, off by default. Opening a report page that is not
  open yet updates its block first, then opens its regenerated page of the same name. Pages that are already open
  are not updated again.
* **Freezing (RPT-033)** removes the block from the reports.
  * Its pages stay as they are, flagged *frozen report page* (`frozen_report_page`) and belonging to no block, so no
    update reaches them.
  * Generating the report again makes new pages beside them.
  * The flag is a page property, so the page filter's criteria can select frozen pages. The Statistics tab counts
    them per page type (PRJ-025).
  * This replaces the earlier block-level `report.frozen` flag, which kept the block and refused updates.

* **Generation order (RPT-020).** The order of report types is a project setting, edited with *Move up* and *Move
  down* in Output to pages. Project reports go type by type in that order: each type's live blocks are updated,
  then its active templates are generated. The table of contents is always last, so it lists the pages made
  before it.
* **Report projects (RPT-034)** are made beside the project or over an existing one. Overwriting asks first, moves the old
  project to the trash and refuses the project that is reported.
* **The text for variable values (RPT-021)** is a setting of the type `Translated`: several lines in each language of the
  project, stored as JSON. A plain text from before counts for every language.
* **Object identifier sorting (RPT-018, PRJ-029)** is a page-sorting mode beside the output group, and like it
  combines with nothing else. Each record's object (its device) makes a block. The block's pages take that object
  as their object identifier, and of the start page's structure only the document type joins it.
* **Forms from templates (RPT-028).** A template's form is the form the report is generated with, as a deviating
  form at creation is.

* **Embedded reports (RPT-017, RPT-023).** An embedded report is a report block placed on a page instead of
  pages of its own.
  * **Placing it.** Select report's *Place on page* is offered while a page is being edited. It starts a command
    whose click puts the form's origin there. With *Current page only*, only records with an object on that page
    are reported.
  * **Its block.** The block names the page and the point. Its objects carry the block (`report_embedded_block`).
  * **Content.** The form is filled once, so records beyond what one form holds are not shown.
  * **Life cycle.** It is listed under its type as "Embedded on <page>" and updated, regenerated and deleted with
    the reports. Freezing refuses it (RPT-033).
  * **Copying.** A copied page takes its embedded reports as reports of its own.
  * **Copied report pages** now leave their block. Before, a copy joined the original's block, so the next update
    deleted it.
* **The Reports tab (RPT-022)** shows the project above the types. *Report settings…* opens the project settings
  filtered to the reports' parts, display and output settings.

## Consequences

* Not done, by choice:
  * the tree's levels have no icons of their own;
  * the placed report shows no outline following the pointer before the click;
  * embedded reports in macros come with Phase 6, as the plan has it.
* Blocks frozen with the earlier flag stay ordinary blocks: no project depends on it yet, so nothing migrates them.
* The template properties RPT-029 lists that report settings do not hold yet, which are page sorting of its own,
  the partial-output form, the project filter, the sheet number and the action hook, are not stored on templates.
  The output settings of the type apply.
