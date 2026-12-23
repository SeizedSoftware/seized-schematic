# ADR-0044: Unplaced connections and the connections navigator

**Status:** accepted (2026-11-10) · **Spec:** CON-022, CON-024…026, CON-029, CON-033…036, CON-039, CON-040 ·
**Builds on:** ADR-0037 (connection model), ADR-0043 (connection properties)

## Context

ADR-0037 gave every connection a type of administration and let the update produce *placed* connections from lines.
ADR-0043 made the update own a placed connection's data, which reach it only through definition points. The spec
also has connections without a line (CON-033): created in the connections navigator, left behind when a definition
point's placement is deleted, used by a definition point that adopts them (CON-034), or placed onto a line
(CON-035). They keep their ends when the functions there are deleted ("empty cells"), may join the same points as
others, and are multi-line or single-line only. Editing a placed connection in the navigator writes to a definition
point (CON-026, CON-044).

## Decision

* **Same class, own data.** An unplaced connection is a `connection` object with type of administration *unplaced*.
  It stores its ends like a placed one; either may be missing. It holds its data itself, starting from the project
  defaults (CON-042), since no definition point carries them. The connection update leaves it alone: it only
  touches *placed* connections (ADR-0037), and a definition point's connections are the placed ones under it.
* **Ends survive their functions.** A deleted function leaves the end's id behind; the navigator shows it empty
  until the end is entered again (`unplaced::set_ends`). Both ends entered: source and target follow the CON-024
  rules (point logic, then placement on one page if the option says so, else device tags; `connection::orient`);
  one end: as entered, so a partial connection's direction can be changed.
* **Edits route by administration.** `unplaced::set_data` writes an unplaced connection's data onto it and a placed
  one's onto its definition point (`definition_point::for_connection`, placing one when it has none), only the keys
  that differ from what the connection inherits, and refuses keys the point's valid-data mode blocks. Ends, function
  definition and representation of a connection are system-owned on placed ones (read-only to users), so navigator
  edits commit as system steps; they stay one undo step.
* **Placement moves data, not objects.** Delete placement of a definition point inserts an unplaced connection with
  the ends and data its connection has and removes the point; the placed connection stays without them while its
  line does. With connected components unplaced in the same step, the placed connection goes and the unplaced one
  remains between the unplaced functions. Place puts an unplaced connection's data on a new definition point on the
  clicked line and deletes it. Use existing copies another connection's data onto a point and deletes it when
  unplaced. All three require the point to lie on exactly one connection.
* **Updates.** A manual update orients the unplaced connections in its scope again (all with Shift or when it
  covers the project, else those of the selected devices).
* **The navigator** is a dock panel: a tree of devices (by the DT of each end) with each connection under both, and a
  list with designation, source, target, function definition, colour, cross-section, type of administration and
  pages, sortable by any column. Its dialog is the definition point dialog with the Connection and Connection graphic
  tabs and the ends.

## Alternatives considered

* *A separate class for unplaced connections:* every reader of connections (reports, numbering, the navigator) would
  have to read two classes, and placing or unplacing would change an object's class.
* *Writing navigator edits onto placed connections directly:* the next update would remove them (ADR-0043), and the
  spec routes them through definition points.

## Consequences

* Reports and numbering read placed and unplaced connections alike and leave out those with an empty end.
* Remainders: potentials of unplaced connections (T4.7), device interconnection and project compression creating and
  dropping them (Phase 7 and Phase 6), the navigator's filter schemes, column configuration, Assign, list with
  preselection, select in tree and table editing (T4.27), global properties (T4.26), revision markers (Phase 6),
  routing and bundling (Phases 7 and 8).
