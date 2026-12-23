# ADR-0107: Single-line representation

**Status:** accepted (2026-11-18) · **Spec:** FLU-001, FLU-002, FLU-003, FLU-005, FLU-006 (T7.5); FLU-007, CON-015, NUM-010~ (T7.6); FLU-004, FLU-008…013, CON-033~ (T7.7); FLU-014…016, FLU-037, PART-037, FDEF-018…028 (T7.8) · **Builds on:**
ADR-0018 (symbol libraries in the project), ADR-0043 (connection definition points), DEV-024 (swapping symbols)

## Context

A single-line schematic shows a component with one or two connection points and a cable as one line.

* **Placing (FLU-001).** A function placed on a single-line page gets a single-line symbol; on a multi-line page it
  gets a multi-line symbol.
* **Swapping (FLU-002).**
  * A symbol swaps to its counterpart in the other representation, keeping DT and function data.
  * A counterpart has the same symbol number and function definition, in the other kind of library.
* **Conductor count (FLU-003).** A connection definition point's "Number of functions" (`3+PE`) is drawn at the
  connection.
* **Terminals (FLU-005).** Single-line terminals carry no parts and no connection data; terminal strip definitions
  still carry parts.
* **Cables (FLU-006).** A cable takes its representation from the page it is drawn on.

What exists:

* The single-line page type and the single-line representation type.
* A placed function takes the page's representation type.
* Cable definition points on single-line pages, associated "Cable", with their own symbols.
* Synchronizing function data between representations (`data.sync_representations`).
* Swapping a component's symbol while keeping its DT (`component::swap_symbol`).

What is missing is any notion of which symbols are single-line.

## Decision

* **A library is single-line or multi-line.**
  * `LibraryInfo::single_line` marks it. It is stored on the project's library object (`symbol_library_single_line`)
    when the library is loaded, and shown in the library table.
  * Symbols carry no flag of their own. Libraries are where single-line and multi-line symbols are kept apart: the
    delivered ones and libraries of the usual kind both are.
* **A delivered single-line library, `IEC_single_line`,** ships with new projects. It holds the single-line
  counterparts of the starter library's power symbols, under the same numbers and function definitions:
  * fuse, circuit breakers, motor protection, overload relay and main switch with one input and one output point;
  * motors with one input point;
  * a terminal with its strip designation;
  * the transformer.

  A symbol may have fewer points than its function, so the counterparts use the same definitions.
* **`project_symbols::counterpart(doc, library, number)`** finds the symbol of the same number and function
  definition in a project library of the other kind.
  * **Placing:** a function placed on a single-line page with a multi-line symbol takes the symbol's single-line
    counterpart where one exists, and the other way round on multi-line pages.
  * **Swapping:** "Swap representation" swaps the symbol for its counterpart and sets the representation type, so DT,
    function data and connection point designations stay.
* **Conductor count.** "Number of functions" becomes connection data inherited from definition points. The scene draws
  it at any definition point carrying it, as a slash across the line with the text beside it, so a value shows
  without first arranging the property.
* **Single-line terminals take no parts.** `Function::takes_parts` is false for a terminal of the single-line
  representation. The property dialog hides the Parts and Connections tabs for it. A terminal strip definition is not
  a terminal and keeps its parts.
* **Cables.** `cable::new_line` sets the representation from the page type: single-line on single-line pages,
  multi-line elsewhere.

### Bundles (T7.6; FLU-007, CON-015, NUM-010~)

* **Bundle connection points are a class of their own,** `bundle_connection_point` (the catalogue's), placed like
  interruption points (ADR-0045).
  * Each is a symbol of the special library: straight (11), angle (12), T-node (13), double junction (14) and
    distributor T-node (15). Variants A–D turn them.
  * They are never functions, so devices, numbering of devices and reports leave them out.
  * Every point lies at the insertion point with its own direction, as a connection symbol's does. Each point is
    *thin* (a single connection) or *thick* (the bundle):
    * straight and angle: one thin point, one thick;
    * T-node: thick through, thin stem;
    * double junction: thick in all four directions (a bundle crossing or branching);
    * distributor T-node: thick through and a thick stem (a bundle splitting).
  * Their data are the catalogue's designation and description. A designation lists the connections the point
    stands for, separated by `,` or `/` (`1,2`).
* **A bundle** is the set of bundle connection points joined by autoconnect lines between thick points, a point's own
  thick points counting as joined. Those lines are drawn thick; everything else stays thin.
* **Tracking.** Every bundle point ends tracking as an open end, as an interruption point does. A thin point's halves
  (`connection::page_halves`) pair up by designation within a bundle: the two points carrying a designation join each
  half at one with each half at the other into one connection, as paired interruption points do. Courses,
  definition points and potential points are both halves'. An entry `1,2` therefore feeds the exits `1` and `2`.
  Bundles lie on one page; across pages through interruption points is T7.7.
* **The check** reports message 005007 (class "Connections") for a designation that occurs once in its bundle, or
  more than twice. A point without a designation joins nothing and is not reported.
* **The page fingerprint** gains each bundle point's id and designation, only on pages that hold some, so no other
  page goes stale.
* **Numbering (NUM-010~).** A format group's "overwrite bundle connection point designations" writes the connection
  designation of the first connection reaching a thin point into the point's designation, as terminal and
  interruption point designations are overwritten.

### Single-line extras (T7.7; FLU-004, FLU-008…013, CON-033~)

* **Interconnect devices (FLU-013, free mode)** generates unplaced connections (CON-033) between the points chosen on
  two devices, pairwise in the order chosen.
  * It makes as many as the smaller side has, and with a cable no more than the cable has conductors free (its
    "number of connections" less those it has).
  * With a cable DT, the connections carry it and are cable connections. A cable that does not exist yet is created
    as an unplaced cable function.
  * A point that is connected already is refused.
* **Bundles across pages (FLU-008).** An interruption point on a bundle line joins the bundle. Paired interruption
  points join the bundles on their pages into one, so designations pair across pages and the connections run over both
  pages. The line between a thick point and an interruption point is thick. Thickness is derived, so it shows
  without an update.
* **Overwrite bundle connection points (FLU-009).** For each connection of the selected cable that runs through a
  bundle, the designation its entry and exit share is replaced by the connection's colour, else by its designation.
* **Multi-line connections on single-line ones (FLU-012, FLU-013 single-line-point mode).**
  * A definition point on a single-line connection stores pairs of connection points (`multi_line_connections`,
    JSON), each with its designation and colour.
  * The pairs come from the unplaced multi-line functions of the connection's source and target devices.
  * The connection update keeps one connection of administration "Multi-line (automatic)" per pair of the graphically
    first point with pairs, named after it (`multi_line_defined_at`). It removes them when the pair, the point or
    the single-line connection goes.
  * Further points with pairs on the same connection raise check message 005008.
  * Interconnect devices opens in this mode from such a point: the devices are fixed, and no cable is offered.
* **Plant overviews (FLU-004).** A cable without connections whose definition line runs between structure boxes has
  those boxes' structure identifiers as its source and target, in the cable navigator and the cable's properties.
* **The bundled cable display (FLU-010)** composes T7.6's bundle points with cable definition lines. A line across the
  thin connections before the entry makes the connections through the bundle its conductors.
* **PLC and network structures (FLU-011)** compose bus ports, single-line cables and cable assignment diagrams, which
  exist already.

### Fluid trades and page types (T7.8; FLU-014…016, FLU-037, PART-037, FDEF-018…028)

* **Fluid power function definitions** are generated from the spec tables by `tools/gen_fluid_definitions.py` into a
  marked block of the delivered library. The rules for what the tables do not give:
  * the point count, from the group name;
  * the report role, from the category;
  * fluid points throughout.
* **Trades** are a closed list: electrical engineering, fluid power, fluid power (undefined), hydraulics,
  pneumatics, cooling, lubrication, cooling lubricant, gas engineering, process engineering, mechanics and general.
  * A function stores its trade in the catalogue's `trade` (code), and its subtrade as free text in `subtrade`
    (registered for functions).
  * Mounting panels are functions, so they take both too.
  * A page's `trade` sets the default for what is placed on it.
  * Fluid trades are the specific ones with "fluid power" and "fluid power (undefined)". "Fluid power" includes the
    specific ones when filtering.
* **New functions** of a fluid power definition take the trade of the page they are placed on when that is a fluid
  trade, else "fluid power (undefined)". Functions of electrical definitions are electrical. Other functions store no
  trade, and read as electrical engineering.
* **Page types.**
  * The new **function overview (fluid power)** page type autoconnects. Its functions take the new representation
    type **function overview (fluid power)**, appended after the existing codes so stored ones stay valid.
  * On a fluid power schematic, a function of an electrical definition takes the representation type pair
    cross-reference.
* **Parts with several trades (PART-037).** A part's trades are its `part.trade_*` flags. When a part has more than
  one fluid trade, placing it asks for one: the part's fluid trades plus "fluid power (undefined)". The answer is
  written to the trade of every function of the device.

## Consequences

* Existing projects have no single-line library; loading `IEC_single_line` (Symbol libraries) gives them one.
  Libraries without the flag are multi-line, so stored data keeps its meaning.
* Single-line terminals placed before this change keep the part references they have. New ones cannot be entered;
  setting the parts of such a terminal to none is still allowed.
