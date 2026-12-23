# ADR-0069: Bill of materials export and import

**Status:** accepted (2026-11-14) · **Spec:** PDAT-032, PDAT-033, SYS-008 ·
**Builds on:** ADR-0068 (bill of materials), ADR-0061 (assignment list files, XLSX), ADR-0072 (parts exchange)

## Context

People edit a project's parts in a spreadsheet and bring the result back into the same project (PDAT-032). The
export carries every field PDAT-033 lists; only a defined subset may come back. No office suite may be required
(SYS-008).

## Decision

* **One table, keys as headers.**
  * `bom_exchange::export` writes one row per entry of `bom::entries`. It ignores the navigator's filter and the
    bill-of-materials settings: every category is included, uncombined, and spares are included.
  * The first row names each column by its property key, with `:slot` added for a slotted property. The import
    finds columns by name, so columns may be reordered or deleted.
  * Four columns identify a row:
    * `reference`: the part reference's id;
    * `project`: the project's id;
    * `category`: `bom::Category::key`;
    * `dt`: the device tag as shown.
* **The field catalogue** (`bom_exchange::fields`) has two parts.
  * **Writable**, in the exchange format of the parts exchange so values return unchanged: part number, variant,
    record type, quantity, function group, part group, part allocation, assembly, item number, and the
    supplementary text and flag.
  * **Read-only**, written as displayed:
    * the full device tag, with and without structures, and each identifier block;
    * higher-level function and installation;
    * mounting site and engraving text;
    * function definition, technical characteristics and automatic function text;
    * representation type, trade and subtrade, and the representation-type flags;
    * mounting panel, reference position, bill-of-materials group, module and suppress flags, project part;
    * placed, placed and unplaced quantity, total quantity, total cable length and total purchase prices;
    * the part's master data: type and order number, designations 1–3, manufacturer, supplier, macro, the
      dimensions, product subgroup, image, external placement, the service and procurement flags, and three
      free properties.
* **Import.** `bom_exchange::import` reads a header row and data rows.
  * It refuses the whole file when a row names another project.
  * A row with a reference takes the row's writable values:
    * on a device, through its Parts rows (`set_rows`, one per device, so device protection holds);
    * for a project part, by replacing the reference with its edited copy.
  * A row without a reference, but with a part number, adds the part. It goes to the device whose shown DT the
    row names, or becomes a project part when no device has that DT (PDAT-032).
  * Empty cells clear a value and add none, so re-importing an unchanged export changes nothing.
  * Connection parts are skipped: they are the connection's own data.
  * Rows that cannot be read are refused one by one, each with its line number; the other rows still import.
  * The app stores missing parts from the parts database first, then commits everything as one step.
* **Formats.** The extension decides: XLSX through the workbook writer and reader of ADR-0061, anything else as
  CSV.
  * `seized_core::csv` is now the one CSV reader and writer. The parts exchange and the device list moved onto
    it.
  * Nothing calls an office program.

## Consequences

* **Columns without a property.** *Cable designation*, the sales prices as part fields, wear, and the separate
  maintenance field are not exported. The parts model has none of them; PDAT-033 names them, but there is no
  value to write.
* **External placement is read-only.** It is a property of the part, not of the reference, so writing it back
  would change every device using the part.
* **Where errors go.** The refused rows show in the navigator. PDAT-032 wants them in message management; that
  comes with the system message log (T5.32).
