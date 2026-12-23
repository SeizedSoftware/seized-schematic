# ADR-0109: The hose line configurator

**Status:** accepted (2026-11-19) · **Spec:** FLU-041, FLU-045, FLU-046, FLU-047 (T7.14); FLU-042, FLU-043, FLU-048,
FLU-049 (T7.15) · **Builds on:** ADR-0108 (hose lines as conduits / lines), ADR-0065 (part references) · **Amended by:** ADR-0274 (DIN 20066 data, project parts)

## Context

Hose lines are functions of the "Hose line definition" of the fluid "Conduit / line" group (T7.12). They are placed on
fluid schematics and given DTs.

The hose line configurator turns their data into a standard-based identification and an ordering type code, by
default after DIN 20066 (2012-01). Its inputs are:

* working pressure;
* nominal diameter;
* hose type;
* length;
* manufacturer;
* manufacturing date;
* the left and right fittings;
* the torsion angle;
* free properties.

The spec's workflow has four steps:

1. Read the selected hose lines into a table (FLU-045).
2. Edit one or many rows (FLU-046), choosing manufacturers and fittings from paged selection dialogs (FLU-047).
3. Close, which writes the results back to the hose lines (FLU-043).
4. Report.

Configuration schemes (FLU-048) hold what the choices offer:

* nominal diameters;
* manufacturers;
* fittings;
* hose groups and their assignment to pressures and diameters;
* free properties;
* the type code format (FLU-049).

Exchange files (FLU-042) carry the same rows.

The catalogue already has the function properties write-back fills:

* `hose_line_identification`;
* `hose_line_length`;
* `manufacturing_date`;
* `max_working_pressure`;
* `torsion_angle`.

The cable data properties (type, cross-section / diameter) and part references (ADR-0065) cover the rest.

## Decision

* **A configuration row is a value, not an object.** `hose::Row` holds the fields above and its full DT. It also holds
  the hose line it was read from, if any, so write-back can find it.
  * The configurator table is a `Vec<Row>` owned by the dialog, as the spec's tool is.
  * Nothing is stored until write-back: that is when the tool closes (FLU-041).
* **Schemes are user settings.** A scheme (`hose::Scheme`, serde) is kept in `user.hose.schemes` with the current one
  in `user.hose.scheme`, as other named schemes are (`numbering::Schemes`), the add-on settings being user settings.
  * The built-in scheme "DIN 20066" is always offered unless redefined. It holds:
    * nominal diameters 5 to 51;
    * fittings of construction types D, N, N45, N90, R, R45, R90, E, P, P45, P90, S, S45 and S90 in series L and S;
    * hose types 1SN, 2SN, 4SP, 4SH and R13 in groups by pressure range.
  * Its manufacturers are neutral placeholders: the scheme is a template, and real manufacturers belong to the user's
    parts data.
* **Hose types offered** for a pressure and diameter are those of the groups that the assignment of the lowest listed
  pressure at or above the working pressure maps, where the diameter lies within the row's minimum and maximum. The
  first is proposed.
* **The identification** is the manufacturer's short name, the working pressure with its unit and the manufacturing
  date as YYMM, joined by " / ". MPa is bar ÷ 10. It is empty until a manufacturer is chosen (FLU-046).
* **The type code** is built from the scheme's ordered format elements:
  * nominal diameter, hose type and length, without units;
  * part group 1 and 2 (the left and right fittings' construction types);
  * torsion angle;
  * separators;
  * free properties.

  An element without a value is left out together with the separator before it. The torsion angle has a value only
  when a fitting is an elbow, whose construction type ends in 45 or 90.

  The DIN 20066 format is hose type `/` diameter, left and right fitting `/` length `/` torsion angle: "2SN/10NN90/800/90".
  Without a length there is no type code (FLU-046).
* **Lengths** are entered with or without a unit and converted to the scheme's length unit, mm by default
  (`connection_data::LengthUnit`).
* **Write-back** applies to a row's hose line, or to the hose line whose full DT matches the row's.
  * It sets the hose line's type (hose type), cross-section / diameter (nominal diameter), `hose_line_length`,
    `hose_line_identification`, `manufacturing_date`, `torsion_angle` and `max_working_pressure`.
  * Its part references become four rows: the left fitting's part, the right fitting's part, the hose type's part, and
    the type code. A choice without a part number in the scheme writes its construction type or hose type.
  * Write-back is one transaction (one undo step).
* **Selection dialogs** page fittings eight at a time, two columns by four rows. A series of ten fittings has two pages
  (FLU-047). Images are shown when the scheme names a file that exists. There is no animation.

### Exchange, schemes and format (T7.15; FLU-042, FLU-043, FLU-048, FLU-049)

* **The exchange file** is the external editing's tab-separated Unicode text: UTF-16 LE with its byte order mark,
  written and read by the same encoder (T6.36).
  * Its header names the columns: the fixed ones, then one per free property of the scheme. Import finds columns by
    header, so a file with fewer columns reads, as the spec expects incomplete files from design departments. The
    type code column is output only; import computes it again.
  * Imported rows are merged into the table by full DT. A row of the same DT takes their data and keeps its hose
    line; the others are added without one.
* **Write-back** of a row without a hose line goes to the hose line whose full DT matches. Rows matching none are
  reported, not written (FLU-043).
* **Schemes are validated on saving.** These are rejected:
  * a hose group number used twice (FLU-048);
  * an assignment to a missing group;
  * more than 200 free properties;
  * a format element naming a free property the scheme lacks.

  The built-in scheme can be edited, which redefines it, but not deleted.
* **The format dialog** adds elements to the end of the format, and moves or deletes the selected one. The preview
  writes the format with placeholders such as `<DN>` and `<Protection>`, as `hose::preview` does.

## Alternatives considered

* *Configuration rows as project objects:* the spec's configurator is a tool working on a copy that writes back on
  close. Persisted rows would duplicate the hose line's own properties and drift from them.
* *Schemes as project settings:* the spec reaches them from the user add-on settings, and one scheme serves every
  project.

## Consequences

* Hose lines report their configuration through ordinary properties and part references, in parts lists and device
  tag lists.
* T7.15 adds exchange files, write-back by full DT for imported rows, the scheme editor and the format dialog on this
  model.
