# ADR-0252: Copper busbars bent in two directions, shaped with the mouse

**Status:** accepted (2026-12-24) · **Spec:** MFG-022…MFG-030 (T14.13) · **Changes:** ADR-0127 (one style per rail, a
path in its own plane, cut-outs taken over always derived), ADR-0141 (unfolds) · **Builds on:** ADR-0236 (3D commands),
ADR-0243 (grips and arrows)

## Context

A rail of ADR-0127 had one bending style and a path in a plane, was placed by typed coordinates and reshaped by typed
bend numbers. The spec allows flat and edgewise bends on one rail, wants its bends drawn with their radius, and has
placing and reshaping done in the 3D view.

## Decision

* **A rail is a line in space with a front.** `copper_rail::Rail` holds the corners of its path and the direction its
  wide front side faces at the start. Each bend turns about the width (flat) or about the front direction (edgewise);
  its style follows from the geometry and is stored only so that properties show it. A path whose bend does neither is
  refused, for a flat bar cannot be bent so. Rails of ADR-0127 are read as they were stored.
* **The model has round bends**, swept with each bend's radius. A leg's straight part is what lies between its bends.
* **Every reshape says where the copper went.** It returns the new rail and, for each stretch of the old legs, where
  that stretch is now. Mounting surfaces keep their identity with their leg, and cut-outs stay at their place in the
  copper, also when a new bend splits their leg.
* **Both wide sides of each leg are mounting surfaces**, so a rail can hang from another one.
* **The commands work as the routing commands do** (ADR-0243): grips at ends, bends and legs, arrows to move along, a
  typed value in place of the last click, a preview in red with the reason where the result is refused. Moving a bend or
  a leg keeps both ends of the rail.
* **A click on a busbar selects its copper bundle, with Shift the busbar alone.** Moved busbars join the active bundle
  unless they are a whole one; duplicates and macros of whole bundles make new ones; a bundle goes with its last
  busbar.
* **Taking over cut-outs is derived, or held.** With the user setting for updating on, a rail shows what lies below it
  at any moment, as before. With it off, what a rail took over is written down with it, and *Update multiple cut-outs*
  writes it anew for the whole layout space. A busbar given another's cut-outs by hand names that one as a source.
* **A part's 3D macro with a bent busbar in it gives the section, the form and the radii**, and the prefabricated flag
  with them.

## Consequences

* An unfold knows on which side a cut-out was made and turns the ones of the back side over; an edgewise bend has an
  arrow to its side.
* Turning a leg can move it into something else: the collision check says so, not the command.
* The bending radius of the dialog offers those of the tables and of the busbars in the project, no list of its own.
