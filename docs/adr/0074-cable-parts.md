# ADR-0074: Cable parts

**Status:** accepted (2026-11-14) · **Spec:** CAB-005, CAB-010, CAB-024…027, CAB-030, CAB-031 · **Builds on:** ADR-0043
(connection properties), ADR-0065 (part references), cable model of T4.20

## Context

A cable part describes its conductors as function templates (CAB-005, CAB-026). Each conductor template carries:
* a connection definition;
* a colour/number;
* a pair index;
* a potential type (PE, PEN, SH, …);
* a cross-section;
* the name of the shield it runs in.

Shields are not templates of their own. A template with potential type SH implies a shield, named by its
colour/number.

Choosing a part for a cable (CAB-024, CAB-025) compares the cable's needs with the part's facts:
* connections needed, including protective conductors and spare connections;
* the voltage;
* the cable type.

The comparison follows a scheme that holds a preselection list. Assigning the part's conductors to the cable's
connections (CAB-026, CAB-027) pairs connections with templates by their identifying properties, and writes the
template's data where the connection's data lives.

The catalogue's `func_tpl.*` keys have no colour/number, pair index, potential type or shield name.

## Decision

* **Hand-written template keys** (as `func_tpl.terminal_designation` in ADR-0073):
  * `func_tpl.connection_color_number`
  * `func_tpl.pair_index`
  * `func_tpl.potential_type` (the potential code, as on connections)
  * `func_tpl.shield_designation`

  The cross-section is the catalogue's `func_tpl.connection_point_cross_section_diameter`.
* **Conductors** are the templates whose definition is a connection definition. Every other template (the cable
  definition) is ignored by selection and assignment. A part's facts are:
  * the conductor count, with PE and PEN conductors counted separately;
  * `part.nominal_voltage`;
  * `part.type_number` as its cable type;
  * the manufacturer.
* **Pairing is computed, not stored.** A connection *overlays* the first free template whose filled identifying
  properties it equals (CAB-027's rule: a value at the template must be the connection's; a blank template value
  matches anything). The identifying properties are definition, shield, pair index, potential type, colour/number
  and cross-section.
  * Connections are taken in CAB-010 order, so the pairing is stable.
  * Templates are taken in part order. A shielded match beats an unshielded one.
  * Moving a connection to another template (CAB-026) writes that template's data, so the computed pairing
    follows the data. Nothing stored can go stale.
* **Where the data goes.** A placed connection's data lives on its definition points (ADR-0043), so assignment
  writes the cable's definition points on the connection. It creates none: CAB-026 says "new data written to the
  line only where empty". An unplaced connection takes the data on itself.
* **Selection schemes** are `numbering::Schemes<SelectionScheme>` in a user setting (TOML, as terminal numbering
  schemes):
  * preselection rows: manufacturer, PE count, allowed connection counts, maximum voltage;
  * the spare-connection rule;
  * "adjust the default number";
  * "transfer all values".

  The first row that yields a part wins. Within a row the part with the fewest adequate conductors wins, then the
  lowest adequate voltage.

* **Cable project parts** (CAB-031) are `part_reference` objects under the project root, marked with the
  hand-written origin `part_ref.project_part = "cable_lengths"`.
  * Running the summation again replaces them, and sets the added-up cables' own cable parts to quantity 0.
  * The bill of materials (ADR-0068, T5.26) will define project parts as a whole and adopt this representation.
  * Until then, nothing else creates project parts.
  * Lengths are added in metres (mm, cm, km, in and ft converted). A part's length is its price unit in its
    quantity unit.

## Alternatives considered

* **Storing the overlaid template's index on the connection:** every edit of the identifying data would have to
  keep it right, and copies and imports would carry stale indices. The spec defines overlaying by the data
  ("overlays a function template if identifying properties match"). Rejected.
* **Shield templates of their own:** the spec says shields are implied by SH conductors. Rejected.

## Consequences

* A connection whose identifying data a user changes by hand can stop overlaying its template. The Edit cable
  dialog then shows that template as free, which is the behaviour the spec describes.
* Assignment needs a part stored in the project, because its templates are read from the project's copy.
