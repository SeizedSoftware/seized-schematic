# ADR-0169: Shortcut scopes

**Status:** accepted (2026-11-24) · **Spec:** HLIB-004, HLIB-070, HPRJ-003, HPRJ-004, HPRJ-005 (T10.78) · **Builds
on:** UI-030 (keyboard shortcuts), GED-006 (reserved keys)

## Context

The keymap (UI-030) binds each key combination to at most one action, application-wide. The page editor already
uses most single letters (D, E, I, K, L, O, P, R, S, T, U, V, Z). The harness module's 3D documents want single
letters of their own: B for a bundle, W for a wire, P for a part. HLIB-004 also binds Z twice: to zoom everywhere,
and to the Z axis lock in the 3D window. It flags that pair in red as a known duplicate.

## Decision

* **An action has a scope: global (the default) or the 3D view.** The scope is part of the action's definition.
  It is where its shortcut works, not where the action can run: the ribbon, the menus and the action interface
  call a 3D-view action anywhere.
* **Lookup goes from the narrow scope to the wide one.** While the mouse is over the 3D view, a key that a 3D-view
  action holds runs that action. Every other key falls through to the global binding. Elsewhere, only global
  bindings count.
* **Two actions conflict only within one scope.** Assigning a key held by another action of the same scope refuses,
  or moves the key when asked, as before (UI-030). A 3D-view binding of a key that a global action also holds is
  allowed. It shadows the global binding in the 3D view, and the dialog shows both entries in red, naming each
  other.

## Alternatives considered

* **A scope for the page editor as well.** All present shortcuts are global and work in the page editor, which
  is where most of them are meant. Scoping them would change what every existing key does outside the editor, for
  no requirement.
* **Duplicates in one scope, with both actions run.** HLIB-070 lets a user keep a duplicate. Running two actions on
  one key is never what the user wants, so a duplicate within one scope stays refused. The red flag is for the
  shadowing that scopes make legitimate.

## Amendment (T14.23)

The harness windows have more environments of their own: any harness window, the 3D documents, the drawings, the
library window, the project structure, and a command that places something. Scopes are ordered by where the user
works: what is being placed comes before the window, the window before the 3D view, and that before the global
bindings. A command several windows share (Hide, Move, Zoom to area) is one action with one key that acts in the
window worked in; where it has nothing to act on its key falls through. The axis locks are actions of the placing
environment, so Z is held twice and shown in red, as HLIB-004 asks.
