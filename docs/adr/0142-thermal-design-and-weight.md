# ADR-0142: Thermal design and enclosure weight

**Status:** accepted (2026-11-20) · **Spec:** MFG-041, MFG-042, MFG-043, MFG-045, AUTO-036, API-053~ (T8.28)
· **Builds on:** ADR-0119 (items), ADR-0127 (copper), ADR-0121 (3D routing), ADR-0126 (machining list)

## Context

Panel builders size the cooling from the power each air-conditioning field dissipates (MFG-042), check that the heat is
spread evenly (MFG-043), and see where it concentrates (MFG-041). They also need each enclosure's real weight (MFG-045).
The catalogue already has the keys:

* the field numbers;
* the simultaneity factors;
* the device power dissipation;
* the project's total per field (100 slots);
* the total weight.

## Decision

### Power dissipation (MFG-042)

* **A placement's air-conditioning field:**
  * its own field number, `thermal_design_air_conditioning_field_device`, when positive;
  * else the number `thermal_design_air_conditioning_field` of the nearest item above it that has one (an enclosure
    or a mounting panel).
* **A device's actual loss** is its part's *maximum power dissipation* × the simultaneity factor.
  * The factor is the placement's own when set, else the project's.
* **A busbar's loss:**
  * applies to a placement with an *operating current* and a part with a cross-section, a conductivity at 20 °C and a
    temperature coefficient;
  * R = 1 / (σ · A) · (1 + α · 45 K) per metre (σ in MS/m, A in mm²);
  * P = I² · R · L, where L is the placement's length: a length-variable item's length, or a copper rail's stored
    unfolded length.
* **The losses are stored on each placement** as `thermal_design_device_power_dissipation`.
* **Each field's total** is stored as the project's `…total_power_dissipation_for_air_conditioning_field`, slot n for
  field n. A field left out of the run keeps its old total.
* **The calculation is a command over the chosen fields.** It writes nothing when no placement has a field.

### Distribution check (MFG-043)

* **Per field:**
  * the field's loads are split at the vertical middle of the item that carries the field number (world Z);
  * one half carrying at least 25 % more loss than the other gives *unequal power dissipation layout in
    air-conditioning field x (power dissipation centre: y)*, where y is the loss-weighted mean height.
* **It runs as a check over the project.** A field with no loss passes.

### Power density (MFG-041)

* **A placement's density** is its loss divided by its footprint:
  * the larger two extents of its stored bounds, in dm²;
  * shown in five classes: up to 1, 2.5, 5 and 10 W/dm², and above.
* **The 3D view's *Power dissipation density* view** colours the placements by class.
* **The airflow, air-conditioned area and reserved area views:** see the amendment of 2026-12-24.

### Total weight (MFG-045)

* **Per enclosure item** (the enclosure function definition), the total is the sum of:
  * its part's weight;
  * the part weight of every placement below it;
  * length-variable items' weight per length × their length;
  * routed 3D connections whose route starts inside the enclosure's bounds: their part's weight per length × the routed
    length.
* **The total is written to `total_weight`.**
* **Two checks:**
  * placements in an enclosure whose part has no weight;
  * enclosures whose stored total differs from a fresh calculation (never calculated, or changed since).

### Actions (AUTO-036, API-053~)

* **`CalcEnclosureWeight`:**
  * in all-cabinets mode it writes every enclosure's total;
  * with `Cabinet`, an enclosure id, it returns that total as the output `TotalWeight` and writes nothing.
* **`CreateEngravingText`:**
  * builds a cable's text as `source / target` from the two ends' full device tags;
  * with `Complete:0` it drops the structure identifiers the two tags share from the left.
* **`ExportEnclosureMachiningAml`:**
  * writes the machining list (ADR-0126) of the selected or all enclosures as AutomationML: an instance hierarchy of
    the enclosure, its machined items and their cut-outs;
  * the layout is ours, not verified against the RiPanel processing centre.

## Consequences

* All the inputs are ordinary properties, so the results are repeatable commands, never background recalculation.
* The results are orientation values; the spec's disclaimer stands.

## Amended 2026-12-23: valid CAEX 2.15 (T14.34)

The enclosure machining file named CAEX 3.0 without being valid in it, and its elements referred to classes that existed
nowhere. It is now CAEX 2.15 like the PLC files (ADR-0268), with the same header, and carries the library
`SeizedSchematicMachining` with the classes. The layout is still ours.

## Amended 2026-12-24: airflow, inputs, weights of assemblies (T14.13)

* **The airflow views draw what the placement's properties say**: the angle air is drawn in from and blown out to, how
  far it reaches, and the box to keep free. A climate control unit's part brings them with its 3D macro; a maker's data
  needs no format of its own.
  * An angle turns in the plane across the placement's width: 0° is straight away from the mounting surface, 90° up.
  * A placement with a reach is a climate control unit: it draws in warm air and blows out cold air. Every other one
    does the opposite.
  * An accessory mounted on it that has an angle of its own, such as an air duct, takes over that side of the airflow.
  * Openings have no property. Cold air is drawn at the lower half of the placement, warm air at the upper half.
* **The calculation has a dialog** with the project's voltage, frequency and simultaneity factor and, per field, the
  temperatures and the installation situation. It shows the fields of the open layout space, or of the project. Voltage,
  temperatures and situation do not enter the formula: they are for whoever lays out the cooling.
* **The busbar formula is confirmed**: it is the linear law R(θ) = R₂₀ · (1 + α₂₀ · (θ − 20 °C)) at 65 °C.
* **A placement weighs what all its parts weigh**, times their quantity. An assembly without a weight has the weight of
  its components, supplemental parts too.
* **Enclosures placed before their size was kept** get it from their model when the weights are calculated.
