# ADR-0101: The engine as a library

**Status:** accepted (2026-11-17) · **Spec:** API-016, API-019…022 (T6.26) · **Builds on:** ADR-0006 (crate
split), ADR-0092 (actions), ADR-0100 (settings and selection) · **Needed by:** T6.27 (scripting), T6.28 (the
headless command line)

## Context

API-016 asks for the engine to be embedded in other programs without a main frame. A console program initialises
it, opens a project, works on the data model and exits. API-020…022 name what such a program does: it creates and
opens projects, creates pages by type and identifying properties, and places window, page and symbol macros,
applying a placeholder's value set to what a window macro placed. API-019 sets the conventions:

* objects share a base type with a type identifier and a textual object id;
* lengths are millimetres;
* properties are addressed by identifier and index, and user-defined ones by name;
* a loop setting many properties stays within a bounded amount of memory.

The engine today is `AppState` in the `seized-schematic` crate, which is a binary. It holds the open projects,
the settings, master data and every service the desktop application calls (page creation, macro insertion,
placeholder value sets, actions). Tests already drive it without a window, so it does not need a frame. It is
only out of reach of other programs. The services are spread over ~150 modules that also hold the egui panels, so
there is no clean service layer to lift out.

Three ways to make it embeddable:

1. **Extract a service crate** (`seized-engine`) holding `AppState` minus the UI. This is the clean end state, but
   it means untangling state and panels in ~150 modules first. It is a large refactor with no feature in it.
2. **Make `seized-schematic` a library with a thin binary**, and give the library one public facade, `Engine`, over
   `AppState`. Programs that embed it compile egui and eframe too, but never open a window.
3. **Re-implement the API on `seized-core` and `seized-store`** alone, as the CLI does for `info`. That duplicates
   page creation, macro insertion, numbering and value sets, and the copies drift.

## Decision

* **Option 2.** `seized-schematic` gets `src/lib.rs` with the module tree. `src/main.rs` calls
  `seized_schematic::run()`. The modules stay crate-private: the library's public surface is `run` and the `engine`
  module. Option 1 stays open, since `Engine` hides `AppState` and callers depend only on the facade.
* **`Engine`** owns an `AppState` built for headless use.
  * `Engine::init(modifier)` loads the user's settings layers like the desktop start. `modifier` names a
    configuration folder below the configuration root; empty means the standard one.
  * `Engine::exit(self)` consumes it, so it cannot be used after exit and is never re-initialised. Ownership
    stands in for the "locking step": every data-model call takes `&mut Engine`, so the borrow checker gives the
    exclusive access a lock would.
  * Dialogs are never shown. Where the application would ask (the insertion-mode prompt), the engine uses the
    setting's non-prompting answer: numbering. Errors come back as `Result`.
* **Projects (API-020).** `create_project(link, template)` creates from a basic project or a backup and opens it.
  `open_project(link)` opens one. Both expand path variables and return a `ProjectHandle`. The engine has one
  current project at a time, like the desktop's current project; opening another makes it current.
* **The data model (API-019).** `ObjectRef` is the common base: the object's class, its textual id and its
  properties, read and written by registry key (or user-defined name) and index, as the property grid parses and
  shows them (ADR-0100). Coordinates and lengths are millimetres, as stored.
  * The engine keeps one undo step (`History::limit` 1), since an offline program has no undo. A loop of property
    writes therefore holds only the last step's changes.
* **Pages (API-021).** `create_page(page type, identifying properties)` accepts only the blocks of the page name:
  the structure identifiers and the page counter. Anything else is refused with the property named.
  Descriptions are set afterwards through the page's properties.
* **Macros (API-022).** One placement call per kind:
  * `place_window_macro(file, variant, page, at)` and `place_symbol_macro(…)` insert through the page-copy
    paste path of ADR-0086, with the macro's handle at the point. They return the stored objects created.
  * There is no move kind. Macro files keep their elements relative to the handle and not where the handle was
    saved, so "relative to the original position" has nothing to be relative to. That is a KNOWN-GAPS row.
  * `place_page_macro(file, overwrite)` inserts the macro's pages with the names and structure they were saved
    with. Pages of the same name are replaced with `overwrite` and refused without it. The dialog's default
    (overwrite preselected when targets exist) is not taken: a program must ask for replacement.
  * `find_placeholder(objects, name)` and `apply_value_set(placeholder, set)` assign a record as MAC-021 does.
* **The acceptance programs** are `examples/count_pages.rs` and tests in `engine.rs`. The CLI keeps its direct
  store commands; T6.28 routes its `run` command through `Engine`.

## Consequences

* Embedding programs compile the UI crates. When that cost or the coupling hurts, option 1 extracts the services
  behind the same `Engine` facade without changing callers.
* Modules move from the binary to the library crate. Dead-code analysis now starts from `run` and `engine`, which
  reach what the binary reached.
* Modal dialogs for offline programs (API-016's "a few selected dialogs") are not provided. That is a KNOWN-GAPS
  row.
