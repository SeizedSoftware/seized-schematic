# ADR-0267: Nets managed by their net definition point

**Status:** accepted (2026-12-23) · **Spec:** CON-009, CON-043…047, CON-050 (T14.18) · **Refines:** ADR-0112 (nets)

## Context

ADR-0112 kept the connections the symbols make and added those of the daisy chains. A net drawn as points without targets
says which connection points belong together, not how they are wired. Then only the chains may make connections, or the
net is wired twice.

## Decision

**When a net is left to its definition point.** The point has daisy chains, and the net has a junction that names no
targets. With the project option "Manage all net connections in the net definition point" it is enough that no junction
names targets. A managed net makes no automatic connections. While the point has no chains, the net connects as
before, so that nothing is lost by placing a point. A point whose chains were all deleted has said that nothing is wired:
its net has no connections until chains are made again.

**Who makes the chains' connections.** The page update that also makes the placed connections. They have the
administration type "net-based" and a course: along the lines where there are any, through paired interruption points onto
other pages, and none through a net-connecting function. So they are numbered, listed, tracked and labelled like all
others.

**Members are stored.** The definition point keeps the connection points of its net. An update of one page can then tell
which other pages it touches without computing every net of the project.

**Own data.** Data of one connection are stored on the definition point per pair of net IDs. A connection definition
point on the line wins over them, and they win over the net's data.

**Taking over.** Placing a definition point takes the existing connections over as chains. The user setting "Deactivate
Specify targets" also ends the targets of the net's junctions.

**Net IDs.** Pasted functions may bring IDs the net has already. The later ones are renumbered and the chains pasted with
them follow. An ID edited by hand does not change the chains: this is how a chain is moved to another point.

**Indexes.** The net index numbers the connections of a net, those of the chains first. The daisy chain index is the place
in the chain. The target order of a point sets the source and target numbers of its connections.

**Names.** The potential and signal chosen on the net definition tab outrank those the lines bring.

**Tracking** colours the lines of a whole net on every page, the junctions included.

**Saddle jumpers** join a net's points only with their project option, which is without effect together with the jumper
optimization of distributed terminals: two rules for one jumper would contradict each other.

## Alternatives considered

* *Computing all nets on every page update:* the cost grows with the project, for each change of a page.
* *Chains as objects of their own:* they would have to be copied and deleted together with the definition point.

## Consequences

* A net-based connection crosses cable lines like a drawn one, where its course follows drawn lines.
* A net-connecting terminal joins all its points.
