# ADR-0054: Terminal strip navigator and strip editor

**Status:** accepted (2026-11-10) · **Spec:** TRM-028…030, TRM-032, TRM-036, TRM-004, TRM-017, TRM-020, TRM-022,
TRM-023, FUN-016, FUN-017 · **Builds on:** ADR-0039 (terminals and strips), ADR-0052 (jumpers), ADR-0053
(distributed terminals)

## Context

Strips are edited mostly as lists, not as graphics:

* The **terminal strips navigator** lists every strip and its terminals, placed or not, with commands to create,
  place, sort and edit them (TRM-028).
* The **Edit terminal strip** dialog shows one strip as a table of selectable columns (TRM-029, TRM-036). Its
  commands reorder rows, sort the strip, make and split multi-level terminals, add manual saddle jumpers and swap a
  terminal's sides (TRM-030). It also moves designations by a number (TRM-032).

A strip's order is device positions and sort codes (ADR-0039). Every order the editor makes must therefore be
written back as those two numbers, and must survive copying, pasting and the update.

## Decision

* **Ordering is core, in `strip_edit`, as changes.** Every command returns a list of changes; the app commits the
  list as one undo step.
  * `devices` gives the strip's rows from the jumper index: a multi-level terminal is one row, and so is a group of
    associated distributed terminals.
  * `write_order` turns a row order into device positions 1, 2, … and sort codes 1, 2, … over the terminals. It
    writes only the values that change.
  * `sort` implements the TRM-030 criteria:
    * *Delete sorting* clears the positions and sort codes.
    * *Numeric* sorts only the rows whose designation starts with a digit, by value, within their own slots.
    * *Alphanumeric* uses the natural order.
    * *Page-based* follows the graphic order the plot frame reports, unplaced first.
    * *By jumpers* is `joined`: rows connected to each other, directly or through others, become neighbours, in
      their first row's order.
  * `move_rows` moves the selected rows past their unselected neighbours, so a selected block stays together.
  * `shift` (TRM-032) adds *n* to the leading number of the designation and to the sort code of the first selected
    terminal and every one after it.
  * `swap_sides` inverts each point's internal flag through the point logic override.
* **Optimizing distributed terminals can combine** (TRM-020): with *allow combining*, `optimize` first reorders the
  strip with `joined`, leaving PE/PEN terminals out unless *also PE terminals* is set, then collects in that order.
* **Jumpers follow the update.** Reordering changes which terminals are neighbours. The commands do not regenerate
  jumpers themselves: the connection update (CON-036) derives the saddle jumpers of the new order, as it does after
  any edit.
* **The navigator** is a dock panel (`Tab::TerminalStrips`):
  * Views: a tree per strip (definition first, then terminals) or a list; DT-oriented or device-oriented. In the
    device-oriented view a multi-level terminal is one node, named after its main terminal, with its levels as
    children.
  * Unplaced terminals are shown in parentheses, distributed ones marked.
  * Selection feeds `selected_terminals`, which takes the editor's selection first, then this navigator's, then the
    device navigator's.
  * Terminals drag onto pages like functions from the device navigator; placed ones are dropped as unplaced copies
    first (TRM-023).
  * Strip menu: Edit, Sort, Generate terminal strip definition, New / New functions (the generate-functions dialog
    with the strip's DT and terminal definition), Properties.
  * Terminal menu: Edit terminal strip, Properties, Edit in table, Go to (graphic), Place, Delete.
* **The editor dialog** (`StripEditor`) holds the strip's key, its own selection and the designations as typed.
  * Designations are written on OK, on Apply and before every toolbar command, so a command sees them. A distributed
    terminal's row writes its designation to all its associated terminals.
  * Rows are the strip's devices, one grid row per terminal; associated distributed terminals share one row, whose
    point designations list all of theirs.
  * Saddle jumper cells show:
    * a dot if the terminal can take saddle jumpers;
    * automatic saddle and switching jumpers as `-` plus the partner, in red;
    * direct connections as `=`;
    * manual jumpers as `+`.
  * Toolbar: Up/Down, Sort, multi-level, manual saddle jumpers, swap, Move by *n*, Go to (graphic) (closes the
    dialog), Columns….
* **Column schemes are user settings** (TRM-036). They are named lists of column keys in
  `user.terminals.strip_editor.schemes`, with the scheme in use in `…scheme`. *Default* is always there. Columns…
  reuses the scheme toolbar of the numbering formats (new, copy, delete, import, export as TOML) with a checkbox
  list and Up/Down order. Unknown keys are ignored, so a scheme from a later version still loads.
* **Insertion** (TRM-022): *Insert > Terminal strip definition* places starter symbol 45. With Shift, inserting a
  terminal inverts the strip choice. Pasted terminals get positions after their strip's last one
  (`positions_for_pasted`).

## Alternatives considered

* *A separate strip order object:* the order would need to be kept in step with every insert, delete and DT change.
  Positions and sort codes are already the spec's model (TRM-004).
* *Regenerating jumpers inside each strip command:* it would make each command an update of the whole project. The
  update already owns that, and its out-of-date markers show it is due.
* *Columns as project settings:* TRM-036 makes them per user, exported to share.

## Consequences

* The editor's columns are read-only except the designation.
* Remainders:
  * T4.18: the Number terminals command in the navigator and dialog.
  * T4.20: the cable columns, the external cables sort, and the connection columns (connection designation, colour,
    cross-section, saddle jumper slot).
  * T4.24: the PLC address column.
  * T4.26: Properties (global).
  * T4.27, the navigator: filters and quick input, configurable list columns, Assign, add to search results, list
    with preselection, select in tree, Go to cross-referenced / all representation types.
  * T4.27, the editor: the graphical preview, the connection-point-oriented view, per-point swap, row height, greyed
    read-only cells, and the block property columns.
  * Phase 5: the part, accessory, preview and check columns and commands, device selection, function templates, and
    New terminals (devices).
  * Phase 6: revision markers.
