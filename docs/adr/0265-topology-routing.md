# ADR-0265: Topology routing, patterns and placement

**Status:** accepted (2026-12-23) · **Spec:** CAB-041, CAB-043…048, CAB-050, CAB-052…054, CAB-056, CAB-058,
CAB-060…063, AUTO-042, CON-039 (T14.18) · **Refines:** ADR-0110 (topology)

## Context

ADR-0110 gave the topology network its objects and its shortest path search. Route always took the whole project and
its results were data without a drawing. The connection point patterns had only the columns the search needs, and the
commands of the navigator were left out.

## Decision

**What a routing connection belongs to.** A routing connection routes one multi-line connection and names it. It is
drawn on a topology page along its paths, or as a direct line while it is not routed. Route takes the selection of a
navigator or of the page, and the whole project when nothing suitable is selected. A single-line connection is not
routed itself, its multi-line counterparts are.

**What Route creates.** A function whose connection has no topology connection point gets one from its pattern. Connections
Route cannot tell apart (two cable cores with the same colour and pair index, one connection point held by several
topology functions) stay unrouted and are reported.

**Splicers.** The track is searched again through the splicers of a connection. A splicer the track cannot reach gives a
message, and the connection keeps the track without it.

**Topology symbols.** A symbol is a topology symbol when it says for which page scale it is made. Its insertion point is
the topology connection point, and it has no other connection points. A page holds real millimetres, so a symbol for
1:50 is fifty times the size of the one for 1:1 and both read the same on paper. The delivered libraries `Topology_1`,
`Topology_20`, `Topology_50` and `Topology_100` are made from one description: a frame with the drawing of the function
category in it. The number of a category's symbol is the same in all four and never changes.

**Which symbol a function gets.** Placing takes, from the project's libraries and the delivered library nearest the page's
scale, the symbol made for the nearest scale, then the one nearest the function definition: the definition itself, its
category, the general one. The delivered library is added to the project with the first symbol used from it. A topology
symbol placed on any page makes its function a topology function.

**What the program draws itself.** Routing points, paths, routed connections and the marks of functions without a symbol
have paper sizes: they are multiplied by the page's scale.

**A topology cable** has a definition of its own in the category of cables. Every rule asks for the category or for what
the definition does in reports, so it is a cable everywhere. Cable definition lines drawn on topology pages get it.

**Lengths.** The automatic length of a path is the length of its line. The page holds real millimetres, so ADR-0110's
multiplication with the page scale counted the scale twice.

**Partial paths.** A partial path leads up or down from a routing point to another level. The second one placed takes the
device tag of the only partial path without a counterpart, becomes the auxiliary function of the pair, and the search
passes from one to the other.

**Height difference.** It follows from the direction and the length of a path and is not a value of its own.

**Pattern.** Connection category and wire termination are stored as the numbers the parts data use. The identities of the
part's connection points are kept apart from their designations, so a local pattern can rename a point and still follow
the part.

**Connection filter.** The project's list holds up to 100 values. A path stores its values, and a switch of its own turns
the filter off without losing them.

**Generated functions.** They are placed by hand, or automatically in columns of ten beside the structure routing point.

**Order lengths.** They are written to the part references as a length and a quantity in delivery units, so a summarized
parts list can show them with placeholder texts like any other property.

## Alternatives considered

* *One symbol library, scaled while drawing:* a symbol would then have a size on the page that its library does not
  show, and a user could not make one for a scale.
* *Keeping the cable definition for topology cables:* the specification names the topology cable, and reports could not
  tell the two apart.
* *Height difference as an input:* it could contradict the length.

## Consequences

* A connection routed in a layout space and on topology pages has one routing connection. The last routing run decides
  what it shows.
* Lengths in a project change when it is routed again, because splicers and partial paths now count, and because the page
  scale no longer counts twice.
* Placed symbols keep their library when the scale of their page is changed. Exchange the symbols for the ones of the new
  scale.
