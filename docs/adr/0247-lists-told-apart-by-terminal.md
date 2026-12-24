# ADR-0247: Imported lists know terminals, sides and cables

**Status:** accepted (2026-12-24) · **Spec:** MFG-034, MFG-035 (T14.12) · **Builds on:** ADR-0111 (harness exchange),
ADR-0113 (pre-planning import), ADR-0130 (device and connection list import)

## Context

The list import knew a device by its full DT only. All terminals of a strip have the same one, so a list could neither
create nor compare them. A wire could not say on which side of a terminal it leaves, nor to which cable it belongs.
Spreadsheets were read from their first sheet, with one row of names.

## Decision

* **A function is found by its DT, then by terminal or pin designation, then by level.** The exchange `File` carries both
  for a function. A row without a designation still means the device's main function.
* **A wire's end names a point and, if the list does, a side.** The point is looked up by its designation. Without one, a
  free point on the named side is taken, so two wires on one terminal do not land on the same screw. What the list calls
  the sides is entered in the dialog, since every company has its own words.
* **A connection that names a cable becomes one of its conductors.** A cable the project does not have is created
  unplaced, with the general cable definition.
* **All point designations of a function come in one cell**, separated by paragraph marks, as the program shows them.
* **Parts are looked up on demand.** Reading the list takes only parts named by number. "Assign parts" tries order number
  and type number, for wires colour and cross-section, and the user can choose a part for a row by hand. The action, which
  has no window, always tries. A part number the database does not have stays in the list, highlighted: it is not silently
  replaced.
* **An IFC file is a table.** Each object with a place is a row, with its identifier, name, description, type, tag and one
  column for each property found. The field assignment then works as for any other list. Wires have no counterpart in a
  building model, so only device lists offer it.
* **Data sources are one module** (`data_source_ui.rs`), used by this import and the pre-planning import.
* **The synchronisation table is an ordinary table of the program**: configurable columns, for the source and the project
  side together, and the filters of the 3D mounting layout and connection navigators. Filters change what is seen, not
  what is imported.
* **Values are imported without the blanks around them.** The row number of such a row is greyed, so that a surprising
  match can be explained.

## Consequences

* A list exported by this program and read again is Identical, terminals included.
* A device list without terminal designations sees one terminal of a strip, the first. The others count as present, not as
  Additional, because the list names their device.
