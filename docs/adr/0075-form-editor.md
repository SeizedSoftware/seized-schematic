# ADR-0075: The form editor

**Status:** accepted (2026-11-14) · **Spec:** MD-025, MD-035…040, MD-044 · **Builds on:** ADR-0027 (symbol editor),
ADR-0066 (forms), ADR-0067 (report pages)

## Context

ADR-0066 made a form a typed value stored as a file, and left editing to "a temporary page" (T5.16). MD-025 asks
that:
* a form opens on a temporary page in the project;
* closing the editor saves the form to the pool and deletes the page;
* editing changes the master data pool, never the project copy.

The page is edited with the graphical editor's tools (MD-025: static elements edited like schematic objects).
The form's own items need tools of their own:
* placeholder texts (MD-036);
* special texts (MD-037);
* dynamic areas (MD-039);
* next-form insertion points (MD-040).

The symbol editor (ADR-0027) solved the same problem for symbols with an *editing project* beside the real one.

## Decision

* **Forms open in a form-editing project**, as symbols do (ADR-0027). It is created next to the open project
  with that project's settings, one page per open form, named by the form. Closing the editor saves every open
  form, closes the editing project and makes the real project current again.
  * MD-025's "temporary page in the project" is met in effect: the page exists only while the form is open and
    the form file is saved when it closes.
  * The real project's undo history, autosave and file never see the editing pages.
  * The editing project's creation and removal are shared with the symbol editor (`editing_project.rs`).
* **A form on a page.** `form_page::page_changes` and `form_page::form_of` turn a form into page content and back:
  * static shapes become graphical elements, static labels become texts;
  * each placeholder text, special text, next-form insertion point and dynamic area becomes an element of its own
    class (`form_placeholder`, `form_special_text`, `form_next_form`, `form_area`). It keeps its data as TOML
    (`form_element_data`) and its position as its geometry;
  * the static form's reporting origin becomes a `form_origin` point, moved but never deleted;
  * the rest of the form (type, handling, rows, columns, separators...) is the page's `form_editor_form`.

  Moving, copying and deleting elements therefore needs nothing new. A dynamic area is its rectangle, drawn from
  any corner; its top and height count (MD-028).
* **What a form cannot keep is named.** Forms hold shapes and plain texts (ADR-0066, `symbol::Variant`). Images,
  dimensions, components and other elements placed on a form page are left out on saving, and saving lists them
  with their count. They are never dropped silently.
* **Placeholder selection** lists the data elements of the form type (FDEF-047) and the listed properties of the
  class each element reports (`form::element_class`):
  * part references and parts by name;
  * connections, pages and the project;
  * the record of a parts list is its part reference;
  * every other element is a function.

  The find field filters property names. The chosen property becomes a one-element block format, which the format
  editor refines (MD-036: "Properties formatted/calculated").
* **Display aids** (MD-044) are user settings:
  * "Properties as numbers" is the symbol editor's setting, now shared by form pages;
  * "Hide placeholder texts" is a new setting;
  * "Form rows and columns" draws the rows and columns from the origin.
* **The check** is `Form::check` (ADR-0066). The Check command shows its messages without changing the form;
  saving applies its repairs and lists them. Both can be saved as a log file.
* **The project copy follows on confirming Output to pages.** Confirming stores the pool's file as it is now
  (MD-011). Before this change it stored the project's existing copy, so an edited form never reached the
  project.

## Alternatives considered

* **A temporary page in the real project:** its edits would enter the project's undo history and autosave. A crash
  would leave the page in the project file. Rejected for the same reasons as in ADR-0027.
* **One property per form element instead of TOML:** every option of every element (summation, alignment box,
  display, filter...) would become a registry property, though nothing but the form editor reads them. Rejected.

* **Graphic assignments (MD-041)** are three tables of the form: index, property/value (wildcards allowed) and
  function definition to a symbol variant of a library the project holds.
  * A placeholder with a graphic source shows the assigned symbol instead of text. "Symbol graphic" (MD-045) is
    a fourth source: the reported component's own symbol.
  * The fill engine carries the graphic as a key through combining and page breaks. Report pages draw it from
    the project's copy of the library, its insertion point at the placeholder's.
  * Forms stored in the project count as users of the libraries their assignments name (`project_symbols::usage`).
* **The page description format (MD-038)** is a list of elements on the form plus the separator between header
  objects. `Form::page_description` evaluates it once per header object on a page. Report generation applies it
  in T5.19, which owns automatic page descriptions (RPT-019).
* **Text boxes (MD-045)** wrap at blanks and after hyphens when the alignment box says so, instead of shrinking the
  text.
* **Across editors (MD-025).** Form elements pasted outside a form page become plain texts and rectangles. Symbols
  placed on a form are saved as plain graphics, without property texts.

## Consequences

* T5.17 (plot frame editor) can open plot frames the same way.
* Report pages now show placeholders as the display mode says: an image or QR code in the alignment box, or a
  hyperlink (GED-043, GED-045, GED-047). Before this change they were always plain text, although T5.15 delivered
  the model for it.
* Moved on: the generated jumper graphics (MD-045) to T5.22; connection forks and cable lines to T5.23; applying the
  page description format to T5.19; dropping form files and office texts to T5.33; macros keeping their property
  texts in forms to Phase 6. All of these need report row sources or features that do not exist yet.
