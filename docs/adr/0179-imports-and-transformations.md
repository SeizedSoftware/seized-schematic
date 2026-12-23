# ADR-0179: Imports and transformations

**Status:** accepted (2026-11-30) · **Spec:** ECF-045 to ECF-048, ECT-031, ECT-032, ECU-074 (T11.29); the tabular and
XML imports follow in T11.30 · **Builds on:** ADR-0061 (list files and the workbook reader), ADR-0017 (external
converters), ADR-0189 (extension points)

## Context

Projects are created from outside data: an interchange file (IMX) that names the components and their values
directly, XML of any shape transformed into IMX by an XSLT stylesheet, CSV files and spreadsheets mapped by a
schema. Everything ends up as the same operation on the model: create or update a project, place components, set
values, update extension points.

## Decision

* **IMX is the canonical import format.** Every other import is turned into the IMX tree first, so one piece of
  code changes the model.
* **Two layers.** `seized-core::config_imx` holds the import tree (projects, libraries, components, typed values,
  maps, lists) and applies it to a model; `seized-io::config_imx` reads the XML with `roxmltree`: `xi:include`
  replaced by the included file's root element (relative to the including file, or a `file:///` URI; a file that
  includes itself is refused), a template's `<importFragment/>` by a fragment's content, and the `<mapping>`'s
  aliases by the real names. A fragment file's root is either the content itself or a `<fragment>` element whose
  children are the content.
* **Applying:**
  * A project of the file's name is updated. Mechatronic roots are unnamed here (absolute names leave them out,
    and naming one would change every reference below it), so `mroot` is only checked against a root that has a
    name, and a new project's root stays unnamed.
    `delete="true"` replaces it, and so does an import that names the project (ECU-074). A new project needs its
    `<libraries>`; libraries the file names are added to an existing project's imports.
  * An import started on a project or component puts the file's components below it.
  * A `<mo>` addresses the parent's child of its name, else creates one of its `typeClass`: on a placeholder of
    the parent that takes the class, else as a child (the level configuration applies). `calcExtensions` updates
    the component's extension points (`oneLevel`) or those below too (`allLevels`) after its children.
  * Values are read by their declared type; an untyped value set on a parameter of another basic type is read as
    that type's literal, which is what a spreadsheet's text cells need. A component path (`.Feeder.Move`) starts at
    the mechatronic root; a parameter that holds no components gets null. `Formula` sets the parameter's project
    formula.
  * A value that cannot be set is a message; the rest of the import goes on. A class or a placement that cannot be
    made stops the import, and nothing is changed.
* **The import is one commit**, so undo takes it back whole.
* **For T11.30:** CSV is converted into a neutral XML table, xlsx and xlsm read through the workbook reader of
  `seized_io::list_file` (ADR-0061) into the same table; XSLT runs in a configured external processor (default
  `xsltproc`), as DXF/DWG conversion uses an external converter (ADR-0017), because no maintained Rust XSLT
  processor exists; the spreadsheet schema (mapping) file and the two built-in key/value schemes are implemented
  natively; `.xls` is refused by name.

## Consequences

* An import is checked completely before the model changes: a broken file, an unknown class or a refused
  placement leaves the model as it was.
* IMX files written for the original tool import unchanged as long as they use its elements; the schema file the
  spec mentions is not needed, since the reader checks the nesting itself.
* Re-importing the same file into a project is idempotent for components (they are addressed by name) and
  overwrites values.

## Amendment (T14.27)

* **`.xls` workbooks are read** with `calamine`, which reads the old binary format and has no native code. The newer
  formats keep the workbook reader of ADR-0061.
* **A header is skipped before the scheme**, a number of rows or everything up to the cell that ends the header
  (ECT-033), so stylesheets need not know it.
* **XML with a document type declaration is refused** before it reaches the XSLT processor. A declaration can name
  external entities, and with them a file sent to a job could read others on the server.
* **The wizard asks for the kind of file first** (ECM-006); it decides the dialogs' file types and which fields apply.
