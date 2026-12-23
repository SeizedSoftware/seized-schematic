# ADR-0253: Symbol schemes and counters of smart connect per trade

**Status:** accepted (2026-12-23) · **Spec:** CON-038 (T14.14) · **Builds on:** ADR-0045 (interruption points),
ADR-0104 (smart connect; its settings are replaced)

## Context

ADR-0104 gave smart connect one interruption point symbol, one distance and one counter for the whole project. CON-038
asks for settings per trade: a scheme of symbols by connection point direction and page side, with variant, property
arrangement and distance, a break point at the unused end of symbols with two connection points, and a counter that also
serves "Find new DT" in the interruption point dialog.

## Decision

* **Trades.** Electrical engineering, fluid power and process engineering have a settings page each. The type of the
  page an interruption point lands on chooses the trade: the fluid page types, the P&ID, and electrical engineering for
  every other one. The keys are `project.smart_connect.<trade>.{scheme, min_digits, filler, alphanumeric, characters}`.
  The keys of ADR-0104 are gone; a project that changed them gets the defaults.
* **Schemes** are stored by name in the project (`project.smart_connect.schemes`), in the format of the numbering
  schemes. A scheme has a row for each of the two sides of a cut (source page, target page) and the four directions of
  the connection point: symbol, variant, name of a property arrangement, distance. Without a variant, the one whose
  first connection point faces the line is taken, so a scheme needs one only for a deviating look. A scheme's name that
  no longer exists falls back to the shipped one-point scheme.
* **Two shipped schemes**, "One connection point" (electrical engineering, fluid power) and "Two connection points"
  (process engineering). The second needs a symbol the special library did not have: 18, a flag in the line with a
  connection point at either end.
* **Break point.** It goes 1 mm beyond the unused connection point, not on it. Autoconnect drops a line that touches a
  break point, and a symbol may have both connection points in one place: a break there would also cut the used one.
* **Symbols on offer** are every symbol of the kind interruption point, in the special library and the project's own.
  `interruption::Placement` therefore names its symbol.
* **Counter.** "Find new DT" gives the next name no interruption point of the project has, by the counter of the page's
  trade. Names are unique over all trades, since points of one name connect whatever their page.

## Consequences

* A shorter line than the distance still ends at the cut end (ADR-0104).
* A project from before gets symbol 18 when the first point of it is placed (`ensure_symbol`).
