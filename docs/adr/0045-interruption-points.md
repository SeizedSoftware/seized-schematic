# ADR-0045: Interruption points and connections across pages

**Status:** accepted (2026-11-10) · **Spec:** CON-002, CON-003, CON-007, CON-016…021, CON-036, EDT-008, EDT-016,
PRJ-032, PRJ-033 · **Builds on:** ADR-0037 (connection model), ADR-0042 (connection symbols), ADR-0043

## Context

ADR-0037 planned connections spanning pages as *partials* joined at open ends, and ADR-0042 left interruption points
as connection symbols for T4.6. The spec makes an interruption point a graphical connection symbol that continues a
connection on another page (CON-002, CON-016), yet gives it a device tag (displayed and full DT, CON-017), a sort code,
a description, a star-source flag and cross-references (EDT-008); points pair by their full DT, roles are derived, a
star source pairs with every other point of its name, otherwise points pair as a chain in their order (CON-021).

## Decision

* **A special symbol in a class of its own.** Symbol 8 of the special library, *Interruption point*: one connection
  point at the insertion point facing the line that ends there, an arrowhead, its DT and cross-reference as text
  placeholders; variants A–D turn it. Placed, it is an object of class `interruption_point` (the catalog's), page
  content on the connections layer, drawn through its arrangement like a component. It is never a function: device
  navigators, numbering and reports leave it out; its DT blocks are stored like a function's and its displayed DT
  comes from its surroundings (`device_tag::shown`), structure boxes included; device boxes give it their structure
  only with the PRJ-033 option, and never their DT prefix.
* **Name, order and pairs.** The name is the full DT. Points of one name are ordered by sort code (100 by default:
  page order, then higher, then further left; lower first, 0 marks a source), and pair as above. The source is the
  star source or the first of a pair. The sort dialog writes ascending codes (10, 20, …) for the order shown, or 100
  everywhere ("Sort graphically"). A point without a partner is an open end, reported by the check runs of Phase 5
  (`interruption::missing_counterparts`).
* **Open ends in tracking.** An interruption point's point takes part in autoconnect lines but is no target: tracking
  stops there and records an *open end*. Per page, `connection::page_halves` gives each function point's courses to
  the interruption points it reaches (a point-wired net hands them to its first function point in connection
  order). `connection::assembled` joins, for every pair of points, each half at one side with each half at the other
  into a connection whose pages, course and definition points are both halves'. Source and target follow CON-024
  (`connection::orient`).
* **The update runs over hanging-together pages.** `connection::expand` adds to the pages an update covers every
  page holding a point named like one on them; `connection::derive` returns the connections complete on each page
  plus the assembled ones. Updating a page therefore also updates its partners' connections (CON-036: "pages reached
  through interruption points"). A page's fingerprint gains its points' ids, names, sort codes and star flags, only
  when it holds any, so no page goes stale with this change.
* **Cross-references** are derived values (`interruption::cross_reference`): a partner's location `/page.column`
  (the column of the page's plot frame holding the point), a star source's (or a point's asking for all) list of every
  other point, `n` per row or column; the EDT-016 project settings choose page names only, full structure
  identifiers, the matrix and the separator. They read the document as it is, so they never go stale.
* **Exchange (CON-007).** Drawing an interruption point over an angle or a T-node replaces it; drawing a connection
  symbol over an interruption point is refused.

## Alternatives considered

* *Interruption points as functions with a definition:* the function definitions follow the spec's tables, which
  have none for them, and every device-oriented feature would have to leave them out explicitly.
* *Assembling over the whole project on every update:* correct but costs a scan of every page; expanding to the pages
  holding the same names keeps the update incremental.
* *A cache of partials* (ADR-0037): halves are computed from the pages an update covers; measuring first, as the
  project's rule is, a cache waits until an update across many pages is shown to be slow.

## Consequences

* A connection's `connection_pages` can hold two pages; `course_of` and `definition_point::connections_of` derive
  over them.
* Remainders: the missing-counterpart message (Phase 5), the Full DT dialog of interruption points with subordinate
  DTs and the per-block ">" marker of extended reference identification, block editing of several points, the
  navigator's filters, columns, list views and the other commands (T4.27), Properties (global) (T4.26), revision
  markers (Phase 6), the display of targets at pairs and stars (T4.9), names equal to potentials (T4.7).
