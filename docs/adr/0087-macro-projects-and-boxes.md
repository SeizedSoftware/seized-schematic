# ADR-0087: Macro projects and macro boxes

**Status:** accepted (2026-11-16) · **Spec:** MAC-002…007, MAC-009, UI-047, GED-048 · **Builds on:** ADR-0005
(settings layers), ADR-0007 (page graphics), ADR-0011 (groups), ADR-0021 (boxes), ADR-0086 (macros)

## Context

Macros are authored in macro projects. There, a macro box on a page marks out what one macro holds, and carries
what the macro file is told:
* its name;
* its variant and representation type;
* its version, source and description;
* its insertion settings;
* its handle.

Generating macros in bulk (MAC-008, T6.8) reads those boxes. A box also travels inside the macros it produces. A box
inserted into a schematic is how the macro navigator finds placed macros and updates them (MAC-004, MAC-011).

Boxes nest:
* an inner macro is inserted into an outer box;
* each box's **type of usage** (defining, referencing, subordinate) says which boxes generation and update take into
  account.

A box's content is usually what lies inside its outline, but users may also assign objects to it explicitly
(MAC-009).

Device and structure boxes (ADR-0021) already give the editor closed outlines on a page that act on what lies inside
them, by insertion point.

## Decision

* **The project type is a project setting**, `project.type`, with two values: `schematic` or `macro`. Switching it
  is an ordinary settings change, stored and exchanged with the other project settings. A macro project
  differs from a schematic project in only a few places, and each of them reads the setting:
  * the Insert macro box command is enabled;
  * connection generation joins no pages through interruption points and makes no bus links (MAC-002: no
    cross-page, bundle or net connections). The connections are regenerated when the type changes;
  * the property display modes of UI-047 apply;
  * the macro box tabs are editable.
* **A macro box is a stored page element**, class `macro_box`, a closed outline like a structure box. Its data are
  properties:
  * type of usage: not specified, defining, referencing or subordinate. A box made in a macro project starts as
    defining;
  * macro name, representation type, variant, version, source project, source/reference and description;
  * manual object assignment, and the assigned objects as a list of ids;
  * the Settings and Macro definition tabs (T6.7 part 2): stored as TOML text in one property each, like block
    formats (ADR-0031).

  It is not a function: it has no DT, takes no part in DT completion, and is never a device. It lies on one of three
  layers by usage, as the spec asks: subordinate or not specified, defining, referencing.
* **A box's content is derived, never stored.** Without manual assignment, the content is every element of its page
  whose anchor (ADR-0021: a component's insertion point, a box's upper left corner) its outline encloses, nested boxes
  included. With manual assignment, the content is the stored ids that still exist. Discarding the assignment
  returns to the spatial rule. Moving an element in or out of the outline therefore changes the content with no
  bookkeeping, and nothing can go stale.
* **Generation and update read the usage.** Subordinate boxes, and every box inside one, are left out of automatic
  generation and of "update all". A macro generated from a defining box records "referencing" in the box it
  carries, so the box is referencing once that macro is inserted. Nothing else changes a usage automatically.
* **The box rides along in its macros.** A macro saved or generated from a box keeps the box as one of its
  elements. Insertion then decides from the box's "Also insert macro box" setting, falling back to the project
  setting, whether to keep the box (part 2).

## Consequences

* The box needs no new storage format; copying, undo, macro files and DXF export treat it as any page element.
* A derived content cannot record that an object was "removed" from a spatial box. Excluding an inside object
  requires a manual assignment, which is what MAC-009 asks for.
* Pages without a box (page macros) keep their macro data in page properties (T6.8, MAC-008).
