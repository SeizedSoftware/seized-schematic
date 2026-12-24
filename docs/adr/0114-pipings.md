# ADR-0114: Pipings

**Status:** accepted (2026-11-19) · **Spec:** PRE-046, PRE-047, PRE-048, PRE-050, PRE-051, CON-028~ (T7.35) ·
**Builds on:** ADR-0046 (potentials and signals), ADR-0112 (nets and net definition points), ADR-0113 (pre-planning)

## Context

A *piping* is the course of one fluid through a P&I diagram: autoconnecting lines, the connection symbols on them and
the components it passes. Its data are a name, a pipe class, a substance, the substance's state and a cross-section
with unit (PRE-048). They come from *piping definition points* (PDPs) placed on lines, directly or by placing a piping
planning object (PRE-046).

PRE-048 says the data travel "as potentials and signals do": across a function where its connection point logic
transfers, stopped by functions with signal isolation. Priority: a connection's own value, then its connection
definition point's, then the piping's. A later connection definition point's pipe class holds from there on.

What exists:

* `potential::assign`, whose signal union-find is exactly that propagation (ADR-0046);
* net definition points, a special-library symbol on a line that is a layer of its net's connections (ADR-0112);
* pipe classes and substances as templates, and piping planning objects as segments (ADR-0113).

## Decision

* **A piping is a signal, minus what the user takes out.** `piping::pipings` runs its own union-find like the signal
  one, but a connection marked `piping_excluded` (route editing, PRE-047) or `separate_substance_at_junction` (the
  branch of a junction, PRE-050) does not join its ends.
* **The PDP** (`piping::CLASS`) is the special library's symbol 17, placed on an autoconnecting line as an NDP is. It
  carries the piping name, pipe class, substance, state, cross-section and unit, and optionally the piping planning
  object it belongs to (`piping_planning_object`). Placing or assigning a planning object copies the object's pipe
  class and substance to the point.
* **Data flow along the route.** From each piping's graphically first PDP, a breadth-first walk over the piping's
  connections assigns every connection its data. A connection definition point on a connection that gives a pipe
  class or substance changes them for that connection and every one reached through it (PRE-048 acceptance). The walk
  writes the result to the connections (`piping_name`, `pipe_class`, `substance`, `state_substance`) during the
  potential update, as potential names are written. A connection's own definition point still wins: the data
  resolution applies it after.
* **Route editing** toggles `piping_excluded` on a connection. Membership (`piping::members`) is what the route
  highlight shows, so a removed line is no longer highlighted.
* **Gaps and interruptions (PRE-051)** are drawing only: the PDP's line stays logically whole. Automatic crossing gaps
  wait for the P&I junction-gap setting; an interruption is a pair of points between which the line is not drawn.

## Piping logic, containers and the pipings navigator (T7.36; PRE-049, PRE-052, PRE-058, NEWS-013)

* **Flow is a direction on each piping connection**, from the end the walk reaches first to the other. The walk
  starts at a direction-defining function when the piping has one (a pump: flow enters at its second point and
  leaves at its first, PRE-049), else at the piping's graphically first definition point, as T7.35 does.
* **Contradictory directions (NEWS-013)** are found by walking downstream from every pump's outlet: reaching another
  pump at its outlet means the two point at each other. The piping is reported once (check 23008).
* **Symbol alignment (PRE-049)** is a pure choice: of a symbol's variants, the one whose first point lies furthest
  along the flow from its second (pumps, compressors, fans, check and control valves, crushers). The app applies it
  when such a symbol is placed onto a P&I line with a known flow; a key still cycles variants as before.
* **Containers (PRE-052)**: a container connection point belongs to the container whose symbol's bounding rectangle
  holds its insertion point, the smallest one when several do. The link is stored (`container`) when the flange is
  placed, so moving the container later does not silently reassign it.
* **The pipings navigator (PRE-058)** groups piping definition points by substance, piping name and state. Deleting
  a piping name deletes its definition points; the next potential update takes the data off the connections.
* **Fluid-character functions (NEWS-013)**: an electrical function on a fluid power page whose definition is a valve
  or an analog or digital sensor must be in the pair cross-reference representation (FLU-024); check 19004 reports
  it otherwise.

## Pipings as drawn and edited (T14.22; PRE-042, PRE-046 to PRE-052, PRE-058, 2026-12-23)

* **Direction is the connection's own source and target.** With the setting "Piping-oriented connection logic" on, a
  connection update turns every connection of a piping into its flow direction; off, the general rule by device tags
  holds. The settings that need it (arrows and their symbol, side and distance) are locked while it is off, and
  switching it offers to regenerate the connections. What decides the flow: pumps, then the piping planning object's
  planned source and target, then the exchange flag of the definition point, then the graphically first point.
* **A junction starts a connection of its own.** The piping's straight course passes a junction; its branch is a
  separate connection, so that substance, arrows and diameters can differ. "Separate substance" keeps the data of
  the trunk off the branch.
* **Containers are derived.** This replaces "moving the container later does not silently reassign it" above: every
  page step links each flange to the smallest container it lies in. A container is a symbol or a box of any size
  (PRE-052).
* **Arrows, gaps and interruptions are special-library symbols on lines** when placed by hand, and computed at drawing
  time when automatic; a computed one is never stored. An arrow placed on a line replaces the automatic one there,
  also one without a graphic. Arrows closer than the minimum distance go, at angles and junctions first; those at
  the ends stay.
* **Crossing lines** get an automatic gap by EN ISO 10628-1: the vertical of two equal ones, else the thinner one.
* **A planned diameter is a length**, a connection's cross-section a text with a unit. Handing it over writes the
  value in millimetres with that unit. The unit setting is for diameters typed at a definition point.
* **Route editing** offers the lines next to the piping only, so that a piping stays in one piece; Shift goes on past
  a component.

## Loop symbols and additional references (T14.22; PRE-044, PRE-054, EDT-006, 2026-12-23)

* **A loop's symbol follows its PCT type.** The placement stores the library, not the symbol; the symbol drawn is the
  one of that library with the loop's type (implementation and site). So changing the type anywhere, in the symbol
  data tab or in a report's editing table, changes the drawing, and no placement can contradict its loop. A symbol
  says which type it draws in one field of the symbol, a cell of the four by five matrix.
* **Half-size symbols have two layers of their own** for their texts, one for loops and one for loop functions, with
  smaller letters (NEWS-026). The layer follows the placement's library; nothing is stored.
* **The markers of the three relevance flags are symbols of the Special library too**, locked against placing: forms
  assign them to property values (MD-041).
* **Additional representation types are directed pairs in one table** in place of one setting per type: a row says
  that a function of the first type refers to its counterpart of the second. Without a row there is no reference.

## Alternatives considered

* *Pipings as nets:* nets stop at every function that is not net-connecting; pipings pass components by their
  potential transfer, as signals do.
* *The PDP as a layer of `potential::layers`:* a layer gives its data to every connection of its group, so a later
  connection definition point could not change the class downstream.

## Consequences

* Direction arrows, piping-oriented connection logic and automatic symbol alignment (PRE-042, PRE-049) build on the
  walk's order: it visits connections from the PDP outwards.
* The pipings navigator (T7.36) lists PDPs by piping name with their members.
