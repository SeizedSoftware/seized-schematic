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

**Marks have paper sizes.** Routing points, paths and topology functions are drawn by the program in millimetres of the
page. They look the same at every page scale, so there are no symbol libraries per scale.

**A topology cable is a cable.** It keeps its function definition and has the representation type Topology. A second
definition would have to be kept in step with the first.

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

* *Symbol libraries per page scale:* the same three marks many times over, and a page would look wrong after its scale
  changes.
* *A definition "topology cable":* every rule that asks for a cable would need a second case.
* *Height difference as an input:* it could contradict the length.

## Consequences

* A connection routed in a layout space and on topology pages has one routing connection. The last routing run decides
  what it shows.
* Lengths in a project change when it is routed again, because splicers and partial paths now count.
