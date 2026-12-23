# ADR-0110: Topology

**Status:** accepted (2026-11-18), refined by ADR-0265 · **Spec:** CAB-040, CAB-041, CAB-042, CAB-048, CAB-053, CAB-059, GED-051 (T7.16);
CAB-043…047, CAB-049, CAB-051, CAB-054, CAB-056, CAB-060 (T7.17, T7.18); CAB-058, CAB-062, FDEF-054 (T7.19); CAB-050, CAB-052, CAB-055, CAB-057, CAB-061, CAB-063, API-053 (T7.20) · **Builds on:** ADR-0018
(functions and components), ADR-0106 (functions with a geometry of their own)

## Context

Topology plans the routes that connections, cables, tubes and pipes take through a building or machine.

* **The network.** It is drawn on topology pages (CAB-040). It is a network of:
  * **routing points:** junctions, wall cut-outs, outlets;
  * **structure routing points:** they stand for a whole structure, such as an enclosure;
  * **routing paths:** they join routing points, topology functions and topology interruption points.
* **Routing paths (CAB-041).** A path is drawn like a polyline. Only its ends snap, and both must lie on a valid end
  object.
* **Path types (CAB-048).** A path has a type, such as pipe, duct or platform. A routed object lists the types of the
  paths it passes, semicolon-separated, in track order.
* **Interactive placing (CAB-053).** Routing points and routing paths are placed interactively, with their properties
  opening afterwards when the user setting says so (GED-051).

What exists:

* The topology representation type.
* The function definitions "Topology routing point", "Topology structure routing point", "Topology routing path" and
  "Topology partial routing path", of report role topology.
* The catalogue keys of routing paths and routed objects: the path's source, target, type and lengths, and a routed
  object's track and path types.
* Functions with a rectangle for geometry (ADR-0106), which the scene draws with their DT.

## Decision

* **A topology page type** (`topology`, short `TO`).
  * It is a logical page that never autoconnects.
  * A function placed on it takes the topology representation type, as single-line pages give theirs (ADR-0107).
* **Routing points and paths are functions,** drawn without symbols. As functions they have DTs, function data, parts
  (at a main function) and the existing dialogs.
  * **A routing point** is a function of a routing point definition with a point for geometry. Its definition decides
    whether it is a structure routing point (CAB-042). The scene draws it as a small circle with its DT.
  * **A routing path** is a function of the routing path definition with a polyline for geometry.
    * Its representation type is always topology.
    * Its ends are stored by object id in `topology_source_of_routing_path` and `topology_target_of_routing_path`.
* **The end rule lives in `seized_core::topology`:**
  * A path needs at least two points, is never closed, and each end must lie on an end object of its page.
  * End objects are routing points, topology functions and interruption points.
  * A path that ends on empty area is refused.
  * Its intermediate vertices are graphics only.
* **Lengths.**
  * The manual routing length is `topology_routing_length`.
  * The automatic length, `topology_routing_length_automatic`, is derived: the polyline's length (its
    product with the page scale until ADR-0265).
* **Path types.**
  * A path's type is `topology_routing_path_type_routing_path`, multilingual text as the catalogue has it.
  * A routed object, a cable function or a connection, stores its track as the ids of the paths it passes, in order,
    in `topology_routing_track`.
  * `topology_routing_path_types` is derived from the track, in the display language: the paths' types,
    semicolon-separated, each type once where consecutive paths share it.
  * T7.18's Route writes the tracks; until then a track is written only by tests and actions.
* **Placing.**
  * "Routing point", "Structure routing point" and "Routing path" are tools of the editor.
  * The routing path tool snaps its first and last click to an end object within reach.
  * The user setting `user.graphics.dialog_on_topology_insert` (GED-051) opens the property dialog after each
    insertion.
  * The property dialog shows a Routing path or Routing point tab with the routing length and path type. A structure
    routing point also shows its Connected structures tab.

### Topology functions (T7.17)

* **A topology function is a separate function of the same device** as the multi-line function it stands for: the
  same DT, the same definition, the topology representation, and a point for geometry.
  * The point is its one topology connection point, where paths end.
  * It is drawn as a small square with its DT. The topology symbol libraries came with ADR-0265.
* **Terminals and strips.** For a terminal, the topology function is its strip's: the terminal strip definition with
  the strip's DT, because only strips are topology functions.
* **One per device, strips once per network.**
  * A device has one topology function. Creating a second is refused, except for a terminal strip.
  * A strip may stand in several networks but once per network: a path that would join two topology functions of
    one device into one network is refused.
  * A network is everything that paths join, found by walking the paths' stored ends.
* **Connection point patterns** (CAB-051, CAB-060). A topology function's pattern is the first of these that exists:
  1. its **local pattern**: a list of points stored as JSON in `topology_local_connection_point_pattern`;
  2. the **part's pattern**: the connection point pattern named at the device's part, read from the project;
  3. points **generated from the device's other functions**: terminal designations for a strip, connection point
     designations otherwise, at (0,0,0).

  A point is identified by its designation, plug designation, level and internal/external index.
  * A local pattern's rows compare with the part's as unchanged, on the part only, or on the function only.
  * "Update connection point pattern" merges the part's points with the generated ones by designation, into a local
    pattern.
  * A point the pattern does not place routes at (0,0,0).
* **Placing.**
  * Functions dropped from the device navigator onto a topology page are placed as topology functions, one per
    click; so are the navigator's selected functions through "Topology function".
  * Cable definition lines drawn on topology pages take the topology representation.

### Routing (T7.18)

* **Routing connections are objects of their own** (`routing_connection`), one per routed multi-line connection, under
  the project.
  * They carry the route:
    * the topology functions at each end;
    * the track, as path ids, with the shown track (path DTs, semicolon-separated) and the path types derived from it;
    * the length in whole mm;
    * the connection point lengths at each end;
    * the manual track specification;
    * protected routing.
  * The multi-line connection's data stay what its definition points give (ADR-0037), so a connection update never
    erases a route. Route writes them anew; Change route sets their specification.
* **The track is the shortest one over the network**, found by Dijkstra.
  * Every routing path between its ends is an edge, weighted by its routing length.
  * A pair of partial routing paths of one DT is one edge between the routing points they sit on, weighted by the
    main one's height difference. It is passed once and named by the main one.
* **Connection filters.** A path with a filter (CAB-054) passes only connections whose criterion property, the project
  setting (connection colour by default), has an allowed value.
* **Track specifications.** A specification (CAB-056) routes through its paths in order, ignoring the filters.
* **Lengths (CAB-049).**
  * A connection's length is the sum of:
    * its paths;
    * both connection point lengths;
    * the project's global extra length.
  * A connection point length is the pattern point's |X|+|Y|+|Z| plus its additional length, plus the topology
    function's extra length.
* **Cables (CAB-049).** A cable's joint path is the track most of its routed connections take. It is written to the
  cable function with the cable length: the joint path, plus the longest connection point length at each end, plus a
  quarter of the extra length at each.
* **Fill capacity (AUTO-042).** A manual path's fill capacity is the cross-sections of the connections it carries
  against its own cross-section, in percent.

### Navigator and reports (T7.19)

* **The topology navigator (CAB-058)** lists routing paths, routing points and targets (topology functions), by kind
  and DT, from `topology::navigator`.
  * Its predefined filters show one kind; find narrows by name.
  * Commands: go to, Cables / connections (paths), Route, Properties and Properties (global). Creating, assigning
    and placing stay with the topology tools of T7.16 and T7.17.
* **What passes a path (CAB-062)** is read from the routing connections' tracks (`report_topology::passing`). A cable
  is one entry, by its main function, when every one of its connections is routed and passed. Otherwise each
  connection is its own entry. The entries are sorted by name: the cable's DT, or a connection's ends.
* **The topology reports** are report types whose keys are their form types (FDEF-054):
  * routed cables / connections: one record per entry;
  * routing path diagram: per path, the path as header, a record per entry passing it;
  * routing path list: a record per path, with its ends as source and target devices.

  Each record carries its cable / connection, the source and target devices and the parts of all three, under the
  form elements' names.
* **The connections navigator** routes its selection (CON-039: Route (topology)) through the same Route as the
  topology actions.

### Topology extras (T7.20)

* **Order lengths (CAB-050).** `routing::order_lengths` adds up, per part number:
  * routing paths: their routing length, for each part they carry;
  * routed connections: their routing connections' lengths, by the connection's part.

  Against the part's delivery length (`part.delivery_length`, mm), the order is
  `units = round(total / delivery + 0.4999)`, and in metres `units × delivery`. 10.5 m with 2000 mm gives 6 units,
  12 m. The summarized parts list does not show it yet; the function and an action do.
* **Connection splicers (CAB-052).** After Route, a routed connection's track is inspected:
  * Every routing point on it with a splicer topology function attached by one path is a splicer it passes. A splicer
    is a function of the "Connection splicer / line connector" category.
  * The splicers are written to its routing connection:
    * `connection_splicers_exist`;
    * `connection_splicers_passed_through`, alphabetical and semicolon-separated;
    * `topology_connection_splicers_passed_through_sorted`, one slot per splicer, from source to target;
    * `topology_distance_between_connection_splicers_and_source`: the track length to the routing point plus the
      attaching path.

  The track is not recomputed through the splicers: it passes their routing points already. A splicer off every
  track is passed by nothing.
* **Structure routing points (CAB-055, CAB-061, CAB-063).**
  * The candidates of a structure routing point are the main functions of its identification structure (its
    non-device blocks) that have no topology function. Routing points, paths, cables and definition points are not
    candidates.
  * Generating gives each chosen function an unplaced topology function and an unplaced, zero-length automatic path
    to the point, marked with the point.
  * Route takes unplaced topology functions when a device has no placed one, so connections between the structures'
    devices get routing connections.
  * The point's connected-structures filter (`topology_connected_structures_filter`, a filter's rows) restricts the
    other connected points: generating at a point takes its own structure's functions, and those of a connected point
    only when they pass the filters of the other points of the network.
  * The dialog of CAB-063 sets which functions are connected. Removing one deletes its generated topology function
    and path.
* **Fill capacity (CAB-057)** stays as T7.18 made it.
* **Actions (API-053).**
  * `Topology` with TYPE CreateFunctions generates at every structure routing point.
  * `ExportSegmentsTemplate` and `ImportSegmentsTemplate` export and import the segment definitions (T7.24).
  * `EngravingText` writes a cable's engraving text: the full DTs of its source and target devices, joined by
    " / ", without the leading structure identifiers they share. With COMPLETE 1 the mounting location is kept.
  * Cabinet weights are `CalcEnclosureWeight` (ADR-0142); the refusing `CabinetTotalWeight` was removed in T14.3.

## Consequences

* Any placed function of the topology representation is an end object, those placed with a symbol on a topology
  page too.
* T7.18 routes over the network these paths form. Routed objects' tracks are derived data recomputed by Route; manual
  track specifications are kept apart from them.
* The routing path properties are catalogued for a class of their own. The registry mirrors them onto functions, and
  the track and path types onto connections.
* Path types are typed per path; offering the values entered on other paths as a list is a gap.
