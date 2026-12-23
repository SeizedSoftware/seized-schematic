# ADR-0027: The symbol editor edits symbols as pages of an editing project

**Status:** accepted (2026-11-05) · **Spec:** MD-014…024

## Context

The symbol editor (MD-014) draws a symbol's variants with the tools of the graphical editor: lines, arcs,
rectangles, texts, the grid and snapping, selection, move, scale (MD-023), the clipboard and undo. Each opened
symbol has its own editor window, and symbols can be paged through. It adds symbol-specific objects:

* connection points with a direction and a number (MD-020);
* placed properties of the future component (MD-021);
* the insertion point, which can be moved but not deleted (MD-014).

It saves one symbol at a time into its library, never the whole library (DEV-017, ADR-0018: one file per symbol).
It is only available while a project is open, because some of its settings are the project's.

Every tool of the graphical editor works on pages of the current project's session: its document, undo history,
canvases and selection. Several projects can be open, one current (T1.28).

## Decision

* **Symbols are edited in an editing project.** Opening a symbol creates a project in the user's configuration
  folder (`symbol-editing/`). It takes a copy of the current project's settings and is opened beside the real
  project, then made current. It never appears in the recent projects. All of the graphical editor's tools,
  undo and windows then work on it unchanged.
* **One page per variant.** Variant B of symbol 12 is page `12.B`, described `library;name:number;variant`, as
  MD-019 names it. The page navigator lists them and its next/previous page commands page through them.
* **Symbol-specific elements are page elements of their own classes,** drawn by the scene:
  * `symbol_point`: a connection point with direction and number;
  * `symbol_placeholder`: a placed property, with property key, index, alignment and angle;
  * `symbol_origin`: the insertion point.

  The symbol's shapes are graphical elements and its fixed labels are texts. The insertion point is the page's
  origin for the variant: saving makes every position relative to it.
* **The symbol's own data lives on a `symbol` object** of the editing project: number, name, description, function
  definition, point descriptions, default variant and placement lock. This is the same class projects keep their
  symbol copies in (ADR-0018). The symbol properties dialog edits it.
* **Saving writes the symbol back.** Saving turns the `symbol` object and its variant pages into an
  `seized_core::symbol::Symbol`, checks it (MD-024), and writes its one file with
  `symbol_store::save_symbol`. Closing the symbol editor asks to save unsaved symbols, closes the editing project,
  deletes its folder, and makes the real project current again.
* **Conversion lives in core** (`symbol_page`): a variant to page elements and back, losslessly for everything a
  variant holds.
* **A symbol may carry its own connection point logic** (`Symbol::logic`, MD-018), adapting its function
  definition's: one entry per function point of the definition. Placing the symbol gives the component that logic
  instead of the definition's. A symbol without a function definition has none. Validation rejects logic of the
  wrong length, so an invalid copy never reaches the editing project or a library file. Choosing another definition
  drops the logic unless it is to be kept.
* **New and deleted variants are new and deleted pages.** A new variant is derived from one the pages show
  (`Symbol::derive_variant`) and opens on its own page, as one undoable step. Deleting a variant deletes its page.
  Variant A cannot be deleted; checking reports a symbol without it.
* **Numbering and checking are page edits.** Numbering connection points by position and the repairs of checking
  (renumbering, removing points that lie on one another, returning elements to standard layers) are undoable
  changes to the pages. What checking cannot repair, it reports in the system messages.

## Consequences

* The symbol editor needs no editing code of its own beyond the new element classes, their tools (insert
  connection point, place property) and the symbol and library dialogs.
* While the symbol editor is open the editing project is current, so project commands (reports, pages from other
  projects) act on it. Closing the symbol editor returns to the real project.
* Updating projects from changed libraries (T3.14) works on the saved library files, not on the editing project.
