# ADR-0071: Accessories, assemblies and modules

**Status:** accepted (2026-11-14) · **Spec:** PART-022…025, PART-021 (summarizing), PART-004 (linked objects),
FUN-037…039 (accessories in device selection), FUN-038 (assemblies and modules at devices) · **Builds on:**
ADR-0064 (the parts database), ADR-0065 (part references)

## Context

A part can carry more than its own data:
* **Accessories** (PART-022): rows naming a part, a variant or an accessory list, required or optional, each with
  an optional accessory placement.
* **Accessory lists**: records of their own with entries.
* **Accessory placements**: records of installation variants with base points for the 3D layout.
* **Positions** (PART-023, PART-024): an assembly or module lists positions of other parts with quantity, item
  number, supplementary text, DT or DT ID, and length. Positions may themselves be assemblies or modules.
* **Break-up settings** (PART-025): per part, for reports and for manufacturing, each resolved through report,
  project and user settings.

Device selection then offers a main part's accessories (FUN-039). It also assigns modules to device boxes,
distributing the positions to the devices inside (FUN-038).

The catalogue has a class for each kind of row:
* `accessory_entry_stored_at_the_part` (`part_acc.*`);
* `accessory_list` and `accessory_list_entry`;
* `accessory_part_in_an_accessory_placement` (`acc_item.*`);
* `assembly_and_module_component` (`asm_item.*`).

On parts it has the flag `part.part_is_accessory` and the break-up keys.

## Decision

* **Rows are child objects, ordered by a position key**, as function templates are (ADR-0064):
  * accessory rows and assembly or module positions are children of their part;
  * list entries are children of their accessory list;
  * placement rows are children of their accessory placement.

  Copying or deleting a part takes its rows along; moving a row moves the whole object.
* **Accessory lists and accessory placements are records** under the database root. Each has a unique name and a
  description. They get tree nodes after the parts node, with their entries edited on a record-specific tab
  (Parts, Placement).
* **References are by part number and variant, or by record name**, as the catalogue stores them. Renaming a part
  or record does not cascade, as with part references (ADR-0065). The parts database rules check what a reference
  must satisfy:
  * an accessory part cannot have accessories;
  * an accessory list entry names an accessory;
  * DT IDs are unique within an assembly or module;
  * an assembly or module cannot contain itself, directly or through other positions;
  * a mechanical module holds plain parts only.

  A dangling reference is reported in the editor, not refused, so records can be entered in any order.
* **A module row needs a DT or a DT ID.** A row with neither is a notice, so new empty rows can be added. A row
  with both is refused.
* **Break-up settings are stored per part** in the catalogue keys:
  * 0 = from settings, 1 = yes, 2 = no;
  * `part.up_to_level` is the level when yes.

  One function resolves a value through its layers (part, then report template, then project or user setting). The
  parts list (T5.20) and the manufacturing export (T5.28) call it.
* **Linked objects in the tree** (PART-004) are computed, not stored:
  * with "expand tree with linked objects" on, a part shows the accessory lists and placements its rows name,
    marked as links;
  * Go to selects the record's own node.
* **Summarizing templates** (PART-021) copies the positions' function templates, recursively and in position order,
  into the assembly or module.
  * A module first gets a device box template.
  * It runs on request and, with the user option on, after each change to positions.
  * The summary replaces only the templates a previous summary made, which are marked.
* **Device selection** offers accessories of the highlighted main part only when they are flagged as accessories
  (FUN-039):
  * required rows are preselected;
  * an accessory list flagged "insert complete" transfers all its entries;
  * other lists open a chooser.

  A module assigned to a device box puts its positions on the main functions inside the box, matched by
  subordinate DT or DT ID (FUN-038). An assembly assigned to a box stays on the box.

## Alternatives considered

* **Rows as slotted keys on the part** (`part_acc.*[n]`): a fixed number of rows, moving a row rewrites every slot,
  and recursion through positions has to scan slots. Templates already use child objects.
* **References by object id**: robust against renaming, but exchange formats (T5.6) and part references
  (ADR-0065) identify parts by number and variant. Ids would have to be mapped on every import and copy.
* **Refusing dangling references**: it forces an entry order (lists before the parts that use them) and breaks
  importing a database in parts.

## Consequences

* T5.5 lands in two steps:
  1. the records, rows, rules, tree, editor tabs and break-up resolution;
  2. summarizing templates, accessories in device selection and modules and assemblies at devices.
* Base points come from 3D macros (Phase 8). Assigning subparts to macro elements by DT ID needs macros (Phase 6).
  Until then, DT IDs are stored and checked but not used at insertion.
* Parts exchange (T5.6) writes and reads the rows and records as they are stored here.
