# ADR-0291: Editing a component's resource in place

**Status:** accepted (2026-12-24) · **Spec:** ECM-009, ECM-010, ECM-046, ECA-042 (T14.26)

## Context

A component's resource is a macro, a template or any other file. The spec asks that it opens from the component in the
editor meant for its type, that the changed file comes back into the model, and that the component then follows an
interface that changed. From a generated page there must be a way back to the component that made it.

## Decision

* **The preferences say what edits which file type** (`user.configurator.editors`): the program itself, what the
  system opens the type with, or a command. Without an entry the program edits macros and texts itself.
* **A macro opens in a project of its own**, in a temporary folder: a page for each variant of a window macro, a page
  macro's pages as they are. Closing that project writes the macro. There is no second macro editor to keep in step
  with the page editor, and everything a page can hold can be edited. A page without a variant becomes a new one; a
  variant whose page was deleted goes. A project nothing was changed in writes nothing.
* **A text opens in the workbench's text view**; its Save saves it.
* **For other programs the file is watched**, because a program the system chose is no child process whose end could be
  waited for. A file is read once it stayed as it is for a moment, since it may still be being written.
* **An internal resource is edited as a copy** and stored in the model again. When its interface (variables, sockets,
  plugs, page structure) no longer matches the class, the synchronization view opens with the differences. It
  transfers one parameter or all.
* **The way back** is a mark. Generated pages and the placeholder objects of placed macros name their component, and
  *Open component in configurator* selects it. A generation told to delete placeholder objects leaves only the pages'
  marks.
* **A macro's structure can be read into a parameter** (`write_macro_structure`): its variants, socket and plug texts,
  variables and value sets, as a list formulas can read.

## Consequences

* A program that crashes while a macro is being edited leaves the temporary project behind; the component keeps the
  macro as it was.
* A component used in a project is not edited there. Its class is, as for everything else of a class.
