# ADR-0154: Harness part definitions

* Status: accepted
* Date: 2026-11-23
* Task: T10.2, T10.3 (spec HPRT-001 … HPRT-005, HPRT-012 … HPRT-016, HPRT-019 … HPRT-021, HLIB-050)
* Builds on: ADR-0002 (property registry), ADR-0064 (parts database), ADR-0153 (the library is the parts database)

## Context

Every harness library item has a type (ADR-0153) and, by type, a set of sections and windows (HPRT-001): a
type-specific property section, a 3D window and 2D windows, each absent, optional or always present. Items carry
global properties (identification, category and family, ERP and external numbers, status), manufacturing data and
managed attributes (HPRT-004, HPRT-005), and the electrical ones carry pins with shared and per-pin settings
(HPRT-012, HPRT-013). Wires store a cross-section that users enter in mm² or AWG; cables hold a tree of wires and
inner cables (HPRT-019 … HPRT-021). Several values are ranges (cross-sections, diameters, temperatures).

The parts database already has 847 catalogued `part.*` properties, many of which are these same data.

## Decision

### The type table

* One table in `seized_core::harness_part` gives, per item type, the availability of the type-specific section and
  of the 3D and 2D windows (`None`, `Optional`, `Required`) and whether the type has pins. The library editor offers
  exactly what the table says; the table is tested against HPRT-001's matrix row by row.

### Reuse the catalogue

* Global and manufacturing properties use the catalogued keys where they exist, so the parts editor, reports and the
  schematic side see the same values:
  * part number and variant (ADR-0064 identity), the category (`part.harness_category`, ADR-0153), the family
    (`part.family`), ERP number 1 (`part.erp_pdm_number_n` slot 1, unique per slot by the existing check);
  * "use in bill of materials" is the inverse of `part.suppress_in_bill_of_materials`;
  * weight per item `part.weight_part`, temperature range `part.temperature_min` / `part.temperature_max`, product
    colour `part.color`, quantity per packaging `part.quantity_packaging`, version `part.version`;
  * the creation and modification dates and the creator are the parts database's stamps (`parts::Stamped`),
    read-only.
* New keys are added only for data the catalogue lacks: the part status (`part.harness_status`: work in progress,
  approved, released, under appraisal (default), active, obsolete, stipulated), cost per item with its unit, lead
  time, and the hidden revision counter.
* The **external numbers** table (type, company, number) is a list of child objects of the part variant
  (`harness_external_number`), one per row, so suppliers and manufacturers may repeat with different companies.

### Ranges

* A range is one property with two slots: slot 1 the lower and slot 2 the upper value; a single value fills slot 1
  only. No new value type: quantities keep their unit groups (ADR-0002), and filters and reports read slot 1 as the
  value where one number is wanted.

### Pins

* Pins are child objects of the part variant (`harness_pin`) of four kinds: single, grouped, ribbon grouped (with the
  inline flag) and connection pin. A part holds at most one grouped pin; pins added in the per-pin table exist only
  under a grouped pin. The full pin name is composed from the item's designation and the pin designation by object
  kind and is computed, not stored.
* The **global pin settings** are properties of the part. Each pin has the same settings as its own properties and a
  `customize` flag. A pin's effective value of a single setting (extra length, stripping length, coating, cavity
  size, sealed) is its own when it has one, else the part's; its wire terminal, cavity plug and cavity seal lists are
  its own only when it is customized (HPRT-013: "customize enables the individual lists"). Changing a global setting
  changes every pin without its own value at once, with no copies to keep in step. *(Amended with T10.3: the first
  text made every setting depend on `customize`, which HPRT-013's acceptance contradicts.)*

### Wires and cables

* A wire's cross-section is stored in mm² (`part.conductor_cross_section`). AWG is derived by ASTM B258
  (d = 0.127 mm · 92^((36 − n)/39), A = π/4 · d²): the AWG field shows the one gauge whose area is within 5 % of the
  stored value, else the range of the two neighbouring gauges. Typing an AWG stores its area. The formula and the
  derived table are one function; the table in the UI is generated from it.
* A cable's content is a tree of child objects (wire, inner cable, shield, filler) with its nesting rules checked by
  the session's rules on every edit, like the other part checks.

### Mandatory data and validity

* Which fields are mandatory, and whether a part is valid (no problem), has warnings or has errors, is computed from
  the part by one function (`harness_part::problems`), never stored. Save refuses a part with errors; warnings are
  shown. The library list shows the computed state.

## Alternatives considered

* **A separate harness part table set**: duplicates the catalogue, splits the data the schematic side already reads.
* **A range value type**: every consumer of `Value` would learn a new variant; two slots of one key cost nothing.
* **Copying global pin settings into each pin**: the spec's "customize" semantics would then need change tracking.

## Consequences

* A harness part is a part: the parts editor shows its harness data under a "Harness" category; the harness editor
  shows the parts editor's data that the harness spec names.
* Filters on a range compare slot 1 unless they name slot 2.
