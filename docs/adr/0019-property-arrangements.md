# ADR-0019: Property arrangements

**Status:** accepted (2026-11-05) · **Spec:** DEV-040, DEV-041, DEV-053

## Context

A component shows some of its function's properties as texts: which ones, where relative to the insertion point,
and how (alignment, angle, size, visibility, value display). The symbol variant's text placeholders give the
"Default setting". Users change this per component (Display tab, dragging a text, T3.7 parts 1–3) and want to
reuse a layout: save it under a name, flag it as the default for a symbol variant, and have overwriting a named
arrangement update every component that uses it (DEV-040). The configuration dialog lists them, counts their usage
and removes unused ones (DEV-041). Arrangements are project data and bound to the symbol variant they were made
for; predefined arrangements stored on symbols come with the symbol editor (T3.15).

## Decision

* **A named arrangement is one object under the project root.** Class `property_arrangement`, holding its
  identifying name (unique per project, never changed), a multilingual displayed name, the symbol it is bound to
  (library, number, variant), its default flag and its placed properties as TOML (`arrangement::Arrangement`, the
  format a component's own arrangement uses). It is project content like the symbol copies (ADR-0018), so it goes
  through the session, undo and project copies with no extra machinery.
* **Components reference named arrangements by name.** A function has at most one of: its own arrangement
  (`property_arrangement`, T3.7 part 1) or a reference (`property_arrangement_name`). The arrangement it shows is,
  in order: its own when made for its current variant; the named one it references, when bound to its symbol and
  variant; the reserved name `Default setting` shows the placeholders; with neither, the arrangement flagged
  default for its symbol and variant, else the placeholders. Overwriting a named arrangement therefore updates
  every component that references it, and flagging one as default changes every component that has not chosen
  otherwise, as inserting does (DEV-040 acceptance) without writing anything to new components.
* **Editing is copy-on-write.** Any change on the Display tab or a dragged text turns the component's arrangement
  into its own (user-defined) and drops the reference. The reset command removes both, which returns the
  component to the default.
* **At most one default per symbol variant.** Saving with "Use as default" clears the flag on the others of the same
  symbol and variant in the same step.

## Consequences

* Usage of a named arrangement is computed, never stored: the functions referencing it, plus, for the default,
  the functions of its symbol and variant that choose nothing. "Remove unused" deletes the named arrangements with
  no usage.
* Turning a component (another variant) makes a reference or own arrangement for the old variant inapplicable; the
  new variant's default shows, and turning back restores the earlier one.
* Import and export of arrangement containers, copy and paste between projects and the 3D placement binding come
  later (DEV-040 rest).
