# ADR-0037: The connection model

**Status:** accepted (2026-11-05) · **Spec:** CON-001, CON-023, CON-024, CON-029, CON-036, DEV-022, DEV-037,
GED-019 (and, as constraints on later tasks, CON-003…011, CON-016, CON-026…028, CON-033)

## Context

Phase 4 makes the drawn schematic electrically meaningful. The spec (CON "Shared rules") separates two things:

* **Autoconnect lines** are pure graphics: a line between two connection points of a schematic page that face each
  other exactly horizontally or vertically (CON-001). They follow the symbols live; the user never draws them.
* **Connections** are data objects with a source, a target and properties (CON-023, CON-029). They are *not live*:
  a connection update produces them from the lines (and later from cable definition lines and net definition
  points), automatically on many actions or on demand (CON-036). Connection symbols (angles, T-nodes, jumpers,
  interruption points) shape the course of lines but are never targets; a connection spanning pages is assembled
  from partial connections (CON-016, CON-029).

The decisions already taken constrain the design:

* Every committed edit is one list of invertible changes, persisted at once in one SQLite transaction (ADR-0001,
  ADR-0003); undo is exact because the transaction carries its own inverse.
* Objects have immutable ids; references between objects store ids (ADR-0004).
* A function is one object: under its page when placed, under the project root when unplaced (ADR-0018). Its
  connection points are numbered; a component's symbol variant gives each symbol point a position and direction,
  and the function's point mapping (FUN-009) says which function point a symbol point stands for.
* Page content is drawn through `io::scene` for the editor and every output (ADR-0015).
* Page copies and macros copy a page's children (ADR-0022). The spec says macros keep definition points but not
  connections, which are regenerated on insertion (CON-026).

## Decision

### Autoconnect lines are derived, never stored

* `seized_core::connection::autoconnect_lines` computes a page's lines from its components' placed connection
  points. Nothing about a line is stored: moving a symbol moves its lines, and an output draws them the same way.
* **Pages that autoconnect:** schematic pages in the broad sense, multi-line, single-line, fluid power and P&ID
  pages (`PageType::autoconnects`). Graphics, overview, panel layout, report and external pages draw no lines.
* **The rule.** Points with a horizontal direction take part along rows (equal y), points with a vertical direction
  along columns (equal x), with a tolerance of 1 µm. Along one row, sorted by x, two *neighbouring* points connect
  when the left one faces right and the right one faces left; a point between them blocks the line. Columns work
  the same way with down-facing above up-facing. Points at the same place with opposite directions connect with a
  line of length zero (symbols placed point to point). Points of the same function never connect to each other.
  Symbol points without a function point (FUN-009 mapping) take no part.
* The scene draws the lines on the new standard layer `Symbol graphic.Connections` (201), in `PageContent::
  connections`: drawn and printed like the other elements, but never hit or selected (CON-001: connection properties
  are not reached by clicking a line).
* **Preview.** The same function, fed with the points of the symbols being placed or moved at their preview
  positions, gives the live preview lines (DEV-022). The editor shows only the lines that touch the moving symbols.

### Connections are data objects produced by the update

* Class `connection`, parented to the **project root**, whatever its type of administration. A connection belongs to
  its two ends, not to a page: a connection spanning pages has no single page, page copies and macros must not carry
  connections along (they are regenerated), and a connection can become unplaced (CON-033) without being moved.
* Stored per connection:
  * `source_function`, `source_point`, `target_function`, `target_point`: the ends, as a function id (ADR-0004) and
    a function connection point number (ADR-0018). Read-only.
  * `connection_kind`: the kind (FUN-007 connection point type), inherited from the source end's point, or the
    target's when the source's is undefined (CON-023, CON-028).
  * `function_definition_key`: the connection definition matching the kind (`Conductor / wire`, `Jumper`, …), until a
    definition point overrides it (CON-029; T4.4).
  * `type_of_administration`: placed, unplaced, net-based, jumper, direct, multi-line, unrouted (CON shared rules).
    The update writes *placed*.
  * `representation_type`: the effective representation (DEV-037): graphic when an end is a graphical function, else
    external when an end is external, else from the page type (multi-line, single-line, P&I diagram). The stored
    "not defined" setting of a definition point (T4.4) is what makes the update derive it.
  * `exchange_source_and_target`: the swap flag, set by the user or a definition point; the update honours it.
  * `connection_pages`: the pages the connection was produced from, so the update of a page finds the connections it
    owns even after their end functions were deleted.
  Display texts (`source`, `target` as DTs) are derived when shown, not stored (T4.5).
* **Identity across updates.** A connection is identified by its unordered pair of ends. An update that finds the
  same pair again keeps the object, its id and every property the user or a definition point put on it, and only
  rewrites the derived attributes that changed. Vanished pairs are removed; new pairs are inserted.
* **Graphical and external functions are targets** (DEV-037: "still counts as a target"); their connections are
  graphic or external connections, which reports, numbering and checks leave out. Connection symbols (T4.3) are
  never targets; they are not functions (ADR-0042).

### Source and target

Decided per connection, in this order (CON-024), by `connection::orient`:

1. **Connection point logic.** An end whose point logic says *source* (or whose counterpart says *target*) is the
   source. Contradicting logic (both source, or both target) decides nothing.
2. **Project option "Determine source and target from placement"** (`project.connections.from_placement`, default
   off): the end placed first graphically is the source: earlier page, then higher, then further left.
3. **Device tag order** (the default): ends compare by their DT block by block in `DEVICE_BLOCKS` order, each block
   by its position in the structure identifier management (PDAT-002, `IdentifierOrder`, higher position = smaller),
   then naturally; then the device identifier naturally (`K1` < `X1`, `X1` < `X2`, `X2` < `X10`); then the end's
   connection point designation naturally (`X1:2` < `X1:5`); then the function id, then the point number, so the
   order is total.
4. **"Exchange source and target"** on the connection swaps the result.

Steps 2 and 3 decide a **function pair** at once: of all the connections between two functions that the point logic
left open, the function owning the smallest end (by the rule of step 2 or 3) is the source of all of them (CON-024:
"one function is source for all").

### What is persisted and what is recomputed

* **Persisted:** connections (above); later connection, potential and net definition points, which are placed
  objects on their page like components (T4.4, T4.9). Per page, from T4.2, `connection_fingerprint`: the
  fingerprint of the content the page's connections were last produced from.
* **Recomputed, never stored:** autoconnect lines, the targets reached by tracking through connection symbols
  (T4.3), partial connections, and potentials and signals (T4.9). They are pure functions of the page content.

### When the update runs

* The update is a pure function from the document and the pages to update to a list of changes. It runs inside
  the committing transaction (`Session::commit*`), after the edit and before persisting, so the edit and its
  connections are one undo step and one database transaction; undo and redo replay the stored changes and never
  rerun it.
* The pages to update are those an edit touched in a connection-relevant way: a function placed, moved, removed,
  re-tagged or changed on it, a connection of it changed, the page inserted, removed or its type changed.
* T4.1 runs it after every edit step (`Session::connections.auto`, on). T4.2 turns that into the user option, adds
  the manual update of the project or the selection, and the full regeneration with Shift that also adopts changed
  project settings (CON-036): an incremental update rescans only changed pages, so a changed project option
  (placement order, identifier order) reaches unchanged pages only through the full regeneration, as the spec says.

### Assembling a connection spanning pages (T4.3 onwards)

* Per page, the update derives a **page graph**: nodes are placed connection points (function, point, position,
  direction, whether the function is a target), edges are autoconnect lines. Tracking walks from each target point
  through non-target nodes (connection symbols, by their target-tracking rules, T4.3) until it reaches target
  points or an **open end**: an interruption point (CON-016) or a page-crossing symbol.
* A page's result is its **partial connections**: complete connections between two target points on the page, and
  half connections from a target point to an open end, keyed by the open end's name.
* **Assembly** runs over the partials of all pages: half connections whose open ends pair (interruption points by
  name and source/target role, CON-016) join into one connection between the two target points. The assembled
  connection records every page it came from in `connection_pages`; a change on any of them reassembles it.
  Assembly reads only open ends, so it stays cheap even when it runs over every page.

### Per page and incremental (T4.2)

* `connection::fingerprint(doc, page)` hashes the page id and the page's connection-relevant content: page type,
  and per component its function id, placed points (position, direction, function point), representation, DT
  blocks, point designations and point logic; later connection symbols' variants and interruption point names. The
  page id makes a copied page differ from its original, so a pasted page is never taken for up to date.
* The update of a page stores the fingerprint it worked from on the page. A page whose current fingerprint equals
  the stored one is skipped; a different one is rescanned. That also gives the status bar markers (UI-012): "*"
  for pages whose fingerprint differs, "#" when the project holds any.
* Partials of unchanged pages come from an in-memory cache keyed by page and fingerprint; a cache miss recomputes
  them from the page (they are pure functions of it), so the cache is an optimisation and never a source of truth.
* T4.1 builds the per-page derivation and the diff; it stores no fingerprints. Nothing in T4.1 assumes the update
  sees the whole project, so T4.2 only adds the skip and the cache.
* *Amended with T4.2.* The fingerprint is FNV-1a over the fields (stable across builds, so a toolchain update does
  not mark every page stale), stored as hex in `connection_fingerprint`, and absent for a page with nothing to
  connect; a page is also stale while connections produced from it remain after it was removed or stopped
  autoconnecting. The cache of partials waits for T4.3, which brings partials: with only autoconnect lines,
  rescanning a page costs no more than checking it. The automatic update is the user option
  `user.connections.update_automatically`; the update on switching to a stale page is an undoable step of its own
  ("Update connections"), like a manual one, so undo stays exact. Bookkeeping properties (the fingerprint,
  `connection_pages`, the end ids) are marked `internal` in the registry: stored and validated, never listed.
* *Amended with T4.3 (ADR-0042).* Connection symbols are objects of their own class `connection_symbol`, not
  functions: function points are the targets, connection-symbol points never are. Their points all lie at their
  insertion point, so the line rule prefers a junction's point at the nearest place and lets a point's own object's
  points at its place neither connect nor block; break points cut lines. Tracking is `connection::PageGraph`; a net
  holding a junction without target specification is chained in connection order. Connection symbols and break
  points join the fingerprint after T4.2's part, which pages without them keep. The cache of partials waits for
  interruption points (T4.6): until then every partial is complete on its page and there is nothing to assemble.
* *Amended with T4.6 (ADR-0045).* Interruption points are the open ends; halves are paired by the points' names (chain
  or star) and the update covers the pages holding points of the same names. The cache of partials waits for a
  measurement that shows the need.
* *Amended with T4.4 (ADR-0043).* "Keeps every property the user or a definition point put on it" becomes: the update
  owns a placed connection's resolvable data (`connection_data::definition_point_keys`) and writes what the project
  defaults and the definition points on its course give, removing what none gives; the exchange flag on a placed
  connection is a result of its definition points. Definition points join the fingerprint after T4.3's part.

## Alternatives considered

* *Autoconnect lines as stored wire objects:* every move would rewrite wires, undo would have to keep them
  consistent, copies would carry stale geometry, and the spec says lines are derived from facing points.
* *Connections under their page, like components:* page copies and macros would carry connections with references
  to the original functions; a connection spanning pages has no single page; unplacing a connection would reparent
  it. The project root holds unplaced functions already, so connections there need no new machinery.
* *Connections recomputed and never stored:* properties set at connections (designations from numbering, the swap
  flag, data written back from the navigator) need a stable object, and the spec has connections that are out of
  date until an update ("#", "*").
* *The update as a separate step after the edit:* two undo steps per edit, and a window in which the database holds
  an edit without its connections.
* *Source and target per connection only:* violates "one function is source for all connections between two
  functions" as soon as two connections join the same functions at different points.

## Consequences

* `Session` runs the connection update inside commits; undo and redo do not. Every edit path (placing, moving,
  deleting, pasting, changing DTs, representation or point logic) gets its connections without code of its own.
* The scene gains a list of drawn-but-unreachable items, and the layer table a standard layer.
* A connection's `connection_pages` and ends name ids; copying pages or projects never copies connections, and the
  update regenerates them for the copies.
* Navigators, reports and numbering (T4.5, T4.11, Phase 5) read connections, never lines.
