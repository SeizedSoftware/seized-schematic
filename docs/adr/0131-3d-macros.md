# ADR-0131: 3D macros

**Status:** accepted (2026-11-20) · **Spec:** P3D-044, MAC-001~ (T8.14) · **Builds on:** ADR-0086 (macro files),
ADR-0119 (layout spaces), ADR-0120 (part models), ADR-0129 (layout space copies)

## Context

P3D-044 stores 3D items as macros:

* a 3D macro has up to 26 variants under one name, like 2D macros (MAC-001);
* it is placed onto a mounting surface at its handle;
* each further *Change rotation angle* turns it 90° counter-clockwise, giving four angles per handle.

The 2D macro files of ADR-0086 already provide named variants, overwrite confirmation and embedded files (the preview
images). Elements are stored relative to the handle, and kinds are told apart by extension.

A 3D item's geometry is a model file in the project's `models` folder, keyed by hash (ADR-0120). A macro must carry
its models, because it is placed into other projects.

Pasting a layout space copy (ADR-0129) already clones a subtree with fresh ids, remapped parents and fresh group tags.

## Decision

* **A fourth macro kind, `Layout3d`.**
  * Extension `.sschlm`, representation "3D mounting layout".
  * Kind-specific behaviour:
    * Page insertion does not offer it.
    * The insert center lists it only for a layout space.
* **What a variant stores:**
  * Copies of the chosen items with everything below them, their logic objects included.
  * Each top-level item's placement is made relative to the handle.
  * The handle is a point typed when saving, by default the layout space origin, with the layout space's axes.
    Without 3D picking there is no clicked handle, so a typed point is the only honest default.
* **Models travel inside the macro file**, as embedded files `models/<hash>.szm` beside the previews.
  * Placing stores them into the target project's models folder first, so hashes stay valid.
* **Placing is cloning plus a transform.**
  * The variant's objects are cloned with fresh ids like a layout space paste (ADR-0129), sharing its cloning code.
  * Top-level items get `surface frame ∘ translation(point) ∘ rotation(k × 90° about the surface normal) ∘ stored
    placement`, with k = 0…3.
  * The insertion is recorded on the top-level items: the macro instance, file and variant (ADR-0086's keys). This
    leaves exchanging and updating open for later.
* **Collision checking (ADR-0123) applies** as for any placing command.

## Consequences

* 3D macros reuse the file format, variant handling and confirmation of 2D macros, with no second storage format.
* A macro file grows with its meshes. Equal meshes are stored once per file.
* The handle cycling with [A], user-defined handles beyond the default, model view jumps, assembly macros and
  placeholder objects in 3D macros are not covered; KNOWN-GAPS records them.
