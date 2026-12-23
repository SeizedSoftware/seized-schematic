# ADR-0030: Table editing of functions

**Status:** accepted (2026-11-05) · **Spec:** EDT-045, EDT-046, EDT-047, DEV-040 (arrangement column), FUN-014 (Edit in table)

## Context

EDT-045 asks for the selected objects in a table: rows from several pages, columns from a per-user scheme
(EDT-047), the DT editable as one column or split into several (EDT-046). It also asks for copy and paste with
spreadsheets and for writing changes back to the objects. The objects are functions, connections, macros,
interruption points, potentials, pipings and pre-planning segments, each kind in its own tab. Edits to the DT
column go through the syntax check of the properties dialog. Read-only cells are greyed.

Only functions exist so far. Connections, interruption points and potentials arrive in Phase 4, macros in
Phase 6, and pipings and pre-planning segments in Phase 7 and later.

EDT-046 gives two split rules. The default rule splits by the DT's parts (partial DT 1 and 2, prefix, identifier,
counter, subcounter). The alternative rule splits by character group (digits, the special characters
`= + - _ / : & * ? , . ;`, everything else). OpenPlan does not model partial DTs or a separate counter; the
device identifier is one text (ADR-0023).

## Decision

* **Functions only, one table.** The window lists the selected functions: those selected on the page, else those
  selected in the device navigator. Placed and unplaced functions appear together. "Refresh" takes the current
  selection. The other object kinds join as tabs when they exist.
* **Split by character group.** With "Distribute the DT over columns" on, only the device identifier is split. A
  change of character group starts a new part; parts beyond the number of columns go into the last column; missing
  parts are empty. Joining the columns back concatenates them, so an untouched row writes back exactly what it
  read. The partial-DT rule is not offered, because its parts do not exist in the data model. For the usual
  identifiers (`K1`, `1V2`) both rules give the same columns.
* **Schemes are user schemes** in the scheme group `table_edit.functions`. A scheme holds the distribute flag, the
  DT column headings (default `Section 1` to `Section 5`) and the ordered property keys. The scheme in use is the
  user setting `user.table_edit.scheme`. Shipping a scheme with a project means exporting it, as EDT-047 says.
* **Every committed cell writes through at once**, as one undoable step. A paste is one step however many cells it
  fills. A single pasted value goes into the paste column of every selected row; a block fills rows in display
  order from the first selected row. The paste column is the column last clicked or edited. Ctrl+C and Ctrl+V
  outside a cell copy and paste rows as tab-separated text.
* **Same checks as the dialogs.** Values are parsed by the property panel's parser, so a quantity column takes
  quantities. A DT, whole or in parts, goes through the device syntax check; a violation opens its dialog and
  changes nothing. A DT the function adopts from a neighbour is greyed, as are read-only properties, the page
  and the definition.
* **The property arrangement is an ordinary column** (DEV-040), chosen in the scheme like a property. It shows the
  arrangement's name, "Default setting", "User defined" for a component's own arrangement, or nothing when none is
  chosen. Typing a name chooses one of the project's or the symbol's arrangements for the component's variant.
  Any other name is refused.

## Consequences

* EDT-045's acceptance example pastes "24-240V" into technical characteristics. The property model makes that
  property a quantity (PRPB-001), so a range is refused there. The test pastes into a text column. Whether
  technical characteristics should become text belongs to the property model, not to table editing.
* Per-cell write-through means no "apply" step and no unsaved state in the window. Undo goes back one cell or one
  paste at a time.
* When connections arrive, their write-back rule (to the connection and to every filled connection definition
  point, placing one if none exists) is new code. The table and scheme framework stay as they are.
