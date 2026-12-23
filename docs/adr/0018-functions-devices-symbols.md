# ADR-0018: Functions, devices and symbols

**Status:** accepted (2026-11-05), own definitions added by ADR-0254 · **Spec:** FUN-001…012, DEV-017, DEV-018, DEV-025, DEV-030…032, FDEF-001…017,
MD-013, MD-019, MD-020

## Context

Phase 3 puts devices on pages. The spec's model (FUN "Core entities"): a **device** is all functions with the same
device tag (DT); a **function** is the smallest logical unit, with one function definition and its connection
points; a **component** is a function drawn by a symbol, and an **unplaced function** has no graphics at all. A
**function definition** comes from a shipped, read-only library (discipline > area > category > group > definition)
and gives a function its connection point logic and default behaviour. **Symbols** live in libraries that are master
data outside projects, edited one symbol at a time in the symbol editor (DEV-017), with up to eight variants A–H plus
a contact-image and a connection-point variant sharing their connection points (MD-019).

Page content is already objects under their page with one geometry value each (ADR-0007), copied with pages by the
page-copy machinery, undone through the session, and drawn through `io::scene` for every medium (ADR-0015).

## Decision

* **Function definitions are a read-only library in `seized-core`.** The delivered definitions are a data file
  compiled into the crate (`core/defs/function_definitions.toml`), read once into a `FunctionDefinitions` index. Each
  leaf has a stable key `discipline/area/category/group/definition` (FDEF-001 `definition_key` under its parents);
  a function stores that key as text. Connection point logic is a list per definition (count fixed, zero or open;
  per point: potential type, intrinsic or not, designation and description recommendations). Users add
  definitions of their own as ADR-0254 says; projects store only the keys, so a later library release improves
  existing projects instead of forking them.
* **A function is one object; placing it reparents it.** Class `function`. A component's parent is its page, like any
  element, and it carries its placement: symbol reference (library, symbol number, variant), insertion point,
  rotation and mirror, and the positions of its placed property texts. An unplaced function's parent is the project
  root and it carries no placement properties at all. Deleting only the placement moves the function to the project
  and drops the placement properties (FUN-055); placing an unplaced function moves it onto the page (FUN-028).
  Undo, page copy, filters and the property system then work on functions without new machinery.
* **A device has no object of its own.** Its identity is the DT, stored on every function as the structure
  identifiers of the project's device structure (the identifier blocks of T1.11) plus the device identifier (prefix
  letters and counter, e.g. `K3`). Functions with equal DTs form the device; the main function is a flag on one of
  them (FUN-001, DEV-031). Changing a device's DT changes all of its functions in one step (DEV-047). Items, parts and
  device definitions (Phase 5) hang off the main function.
* **Symbol libraries are directories of symbol files.** A library is a folder `<Name>.oplsym/` with `library.toml`
  (name, description, read-only flag for the special libraries) and one `<number>.toml` per symbol: number, name,
  function definition key, connection points (number, position, direction, description), the variants' graphics as
  `seized_geom::Shape` values, and the text placeholders with their formats. One file per symbol makes saving a
  symbol touch only that symbol (DEV-017) and keeps libraries readable and diffable.
* **Projects keep copies of the symbols they use.** Loading a library into a project (MD-013) and placing a symbol
  store a copy of that symbol as an object of class `symbol` under a `symbol_library` object of the project. A
  component references the copy, so a project opens, prints and exports without its libraries, and "update symbols
  from changed libraries" (DEV-021) compares copies with the library files.
* **Drawing goes through the scene.** `io::scene` turns a component into its symbol variant's shapes transformed by
  the placement, plus its placed property texts, so the editor, PDF, images, printing and DXF draw devices the same
  way.

## Alternatives considered

* *A device object owning its functions:* duplicates the DT, and every DT edit would have to move functions between
  devices; the spec defines the device by the DT.
* *Separate component and function objects:* a component carries exactly one function and an unplaced function has
  no component, so two objects would only add a link to keep consistent.
* *Symbol libraries as SQLite files like projects:* atomic, but opaque and not diffable; per-symbol saving is as
  simple with files, and libraries change far less often than projects.
* *Placed symbols referencing library files directly:* a project would draw differently, or not at all, on a computer
  with other libraries.

## Consequences

* The property catalogue gains the function and symbol classes; T3.1–T3.4 define their properties.
* The device navigator, find and table editing work on `function` objects across pages and the project root.
* Connections (Phase 4) attach to a function's connection points by number, which the symbol copy positions.
