# ADR-0008: Layers

**Status:** accepted (2026-11-04) · **Spec:** PDAT-014..021, GED-027, GED-054, PRJ-013 · **Amends:** ADR-0007

## Context
Every drawing element belongs to a layer (PDAT-014). The layer gives the element's appearance where the element has
no value of its own (colour, line type, thickness, pattern length; text sizes for texts) and decides whether it is
shown, printed, drawn behind everything (background, GED-027) and, for DXF, locked. Layers are per project. Standard
layers are always present and can be customized but not renamed or deleted; users add their own (PDAT-015, PDAT-017).
Layer configurations are exported and imported (PDAT-020) and synchronized between projects (PRJ-013). Elements are
copied between pages and projects (GED-024, PAGE-018).

ADR-0007 sketched the element's layer as an `ObjectId` reference.

## Decision
* **Layers are identified by number.** Each layer has a numeric id (PDAT-014): standard layers carry it in their name
  (`OPENPLAN100`), user layers get ids from 1000 upwards. An element stores its layer as the integer property `layer`;
  absent means the default layer of its kind (general graphics for graphical elements). This replaces the `ObjectId`
  reference of ADR-0007: renaming a layer changes no element (PDAT-017), standard layers mean the same in every project,
  and copies between projects keep their layer without a lookup.
* **Standard layers live in code, overrides in the project.** `seized-core` defines the standard layers with their
  defaults. A project stores a `layer` object (under the project object) only for a user layer or for a standard
  layer whose properties were changed. The effective layer table merges the two by id. No migration is needed when
  standard layers are added in later versions, and resetting a standard layer is deleting its object.
* **Format falls back to the layer.** An element's format property, when absent, comes from its layer, then from the
  built-in default. Visibility is three-valued on the element (from layer, invisible, visible) and the element's value
  wins (PDAT-014).
* **Layer objects are ordinary objects.** Creating, changing and deleting layers are `Change`s: undoable, persisted
  immediately, shown in the property editor; the layer management table edits them through the same path.
* **Between projects layers match by name.** Import/export files and project-data synchronization identify user
  layers by name and give them a free id in the target; elements copied into another project are mapped to the target
  layer of the same name when their user layer's id means another layer there.

## Alternatives
* *Every standard layer as an object in every project:* uniform, but needs seeding and a migration for every new
  standard layer, and an untouched standard layer would be indistinguishable from a deliberately configured one.
* *Layers as settings (ADR-0005 layers):* settings have no undo and no per-object reference; layers would leave the
  property editor and filters.
* *`ObjectId` references (ADR-0007):* stable within a project, but meaningless in any other project and the
  standard layers would differ per project.

## Consequences
* `Format::of` takes the element's layer; the editor resolves layers once per page content build.
* The layer object class gets its properties in the property registry (name, description, id, the format and text
  values, visible, print, locked, background, scalable, 3D).
* Copy paths between projects (element paste, page copy, basic projects) map user layer ids by name.
