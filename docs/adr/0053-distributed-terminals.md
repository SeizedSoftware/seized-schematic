# ADR-0053: Distributed terminals

**Status:** accepted (2026-11-10) · **Spec:** TRM-017…020, TRM-024, CON-028 · **Builds on:** ADR-0039 (terminals and
strips), ADR-0052 (jumpers), ADR-0048 (cross-references)

## Context

One terminal function can be shown by several placed terminals: *distributed terminals*. Each one shows some of the
function's connection points (TRM-017). A potential terminal with points a–h, for example, is shown as eight placed
terminals.

The distributed terminals of one function:

* are one row in the strip and one device for jumpers;
* refer to each other by cross-reference;
* are joined by internal jumpers, so potentials pass (TRM-018, TRM-019).

With *jumper optimization*, drawn connections only show which terminals are connected; the saddle jumpers between
neighbouring terminals are generated instead (TRM-019). *Optimize distributed terminals* collects them into terminal
functions and designates them (TRM-020).

## Decision

* **Association is derived.**
  * Distributed terminals (the catalog flag `distributed_terminal`) with the same function definition, full DT,
    terminal designation, level and distributed terminal index are associated. They are ordered by their smallest
    connection point designation. Terminals without a designation are never associated.
  * The first of them is the main terminal, else the one with the smallest designation.
  * Each distributed terminal is a function of its own that holds only the point designations it shows. Inserting
    one therefore clears the definition's default designations.
* **One device of the strip.** The jumper index (ADR-0052) treats associated terminals as one device, so jumper
  neighbours are terminals, not their distributed parts.
* **Jumpers.**
  * A drawn connection between associated terminals is an internal jumper.
  * With *connect associated distributed terminals automatically* (on by default), or with jumper optimization, the
    update chains each group by internal jumpers between consecutive members' last points.
  * With jumper optimization:
    * Drawn connections between distributed terminals of one strip lose their jumper kind; they only show
      connectivity.
    * Neighbouring terminals that drawn connections join, directly or through others, get a saddle jumper from the
      first distributed terminal's last point to the next one's.
  * Each generated saddle jumper takes the data of a drawn connection it stands for. A wanted connection's `layer`
    adds that connection to the property resolution after the potential's: the *jumper generation* layer of
    CON-028.
  * With automatic connection off, a check message reports unconnected associated terminals.
* **Cross-references** (TRM-017). The first of a group refers to the others, and the others to the first. This comes
  before a device's own cross-references in `xref::targets`.
* **Optimize distributed terminals** (TRM-020) works on the strips of the selected terminals, or all strips.
  * It collects a strip's distributed terminals, in strip order, into functions of their definition's point count:
    * *not keeping designations*: by DT, numbered 1, 2, … past the strip's other terminals;
    * *keeping designations*: by DT and designation, told apart by the distributed terminal index, which is kept or
      reassigned.
  * Each function's first member becomes the main terminal, the others auxiliary.
  * Point designations come from the definition's first set (else 1…n) unless they are kept.
* **Insertion** (TRM-024): *Insert > Distributed terminal* places the starter terminal as a distributed terminal,
  with the project's definition for them where it is a terminal definition. It joins strips as ordinary terminals do
  (TRM-022).
* **Project settings**, under *Terminals/Distributed terminals*: the definition, *placing from number of connection
  points*, automatic connection, and jumper optimization. The Terminal data tab edits the flag and the index.

## Alternatives considered

* *One function with several placements:* every placed component is a function of its own in this model
  (ADR-0018). Association keeps that, and only the derived views merge.
* *Storing the internal jumpers as drawn connections:* they would need to be kept in step when terminals move
  between groups. Generating them on the update keeps them right.

## Consequences

* Remainders:
  * T4.17: merging associated terminals into one row, the navigators' icon, and combining connected terminals on
    optimization.
  * T4.26: merging them for global editing.
  * Phase 5: reports, the parts given on optimization, and inserting them as devices with the placing threshold.
  * Phase 7: the incompatibility with net-based connections.
