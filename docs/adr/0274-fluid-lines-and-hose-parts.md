# ADR-0274: Fluid lines, their parts and the hose line configurator's data

**Status:** accepted (2026-12-23) · **Spec:** FLU-028, FLU-029, FLU-032, FLU-033, FLU-035, FLU-038…043, FLU-045…049
(T14.21) · **Builds on:** ADR-0108 (fluid connections), ADR-0109 (hose line configurator), ADR-0074 (project parts)

## Context

A fluid connection was numbered like a wire, its dimensions were typed, and what the hose line configurator chose could
not be read back in full: the construction types of the fittings, the manufacturer and the free properties were lost once
the dialog was closed. The scheme after DIN 20066 offered five hose types and invented manufacturers.

## Decision

* **A line ID** (ISO 1219-2) is an optional line number, a hyphen and the technical information: `Ø` with the nominal size
  of a tube (`2-Ø20`), with outside diameter and wall thickness, or the inner diameter, of a pipe (`1-Ø30x5`, `3-Ø10/6`).
  * It is read by `line_id`, written by the delivered numbering scheme, and compared with the connection by check 19005.
* **Each fluid trade has connection defaults of its own**: definition (tube, pipe or hose), diameter, length and type.
  They apply below everything a definition point gives.
* **Dimensions come from parts.** A line's ends take, in this order, what is typed at a definition point, what the hose
  line, piping or conduit has, what the connection's part has, and the outside diameter of a pipe's or tube's part.
  * They are derived with the connection, not copied: another part, another dimension.
  * The configurator copies the dimension of the fittings' parts to the hose line's ends, as FLU-040 asks.
* **The part chosen for a conduit's type** replaces its type, number of tubes, diameter and dimensions without asking
  (FLU-033). One tube leaves the number empty.
* **What the hose line's own properties cannot tell** is kept as JSON in `hose_line_configuration`: the construction types
  and series, the manufacturer, the pressure unit and the free properties. Hose lines written before read back from their
  identification and part rows.
* **A part template makes a project part** of the type code, copied from the template, with the hose line's manufacturer
  and end dimensions. `Fluid-Hose-1` is among the sample parts.
* **The scheme after DIN 20066** offers the hose types of EN 853, EN 854, EN 856, EN 857 and ISO 3862 by the working
  pressures these rate them for, and names some manufacturers for the identification. It has no part numbers of theirs.
  * The text of DIN 20066 and the hose standards was not at hand. The ratings are the commonly published values: check
    them against the standard, or the manufacturer's data sheet, before ordering.
  * The torsion angle is counted clockwise, seen along the hose from its left end. The dialog's drawing says so.
* **Report schemes are delivered as data** (`fluid_schemes`): pipes and tubes, by trade, by pressure / control port, and the
  conduit and line plans. Filters of the same names are offered in the navigators.

## Alternatives considered

* *Copying a part's dimensions onto the connection:* it goes stale when the part changes, and a typed value could not be
  told from a copied one.
* *A property for each choice of the configurator:* the scheme's free properties are open-ended.

## Consequences

* The sample basic project "Hydraulics" is drawn with configured hose lines; a test reads each back in full and finds it
  in the conduit and line plan.
* Conduits keep the structure category of cables: the project structure has no category of their own (PRJ-026).
