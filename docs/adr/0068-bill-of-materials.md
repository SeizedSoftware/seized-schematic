# ADR-0068: Bill of materials

**Status:** accepted (2026-11-14) · **Spec:** PDAT-023 to PDAT-031, PDAT-034 ·
**Builds on:** ADR-0064 (parts database), ADR-0065 (part references), ADR-0074 (cable parts)

## Context

The bill of materials is the project's current parts data, edited centrally (PDAT-023). It belongs to the
project, not to the parts master data, and is reread whenever it is opened. The part reports list what it lists
(PDAT-029).

## Decision

* **Read from the document every time** (`bom::entries`), with no stored copy. An entry is one of:
  * a part reference with its device;
  * a device without parts, stood for by its main function;
  * a project part, i.e. a part reference of the project root (PDAT-027);
  * a connection's part, once per connection (PDAT-030).

  Entries sort by DT, a device's parts in their row order, and project parts come last, alphabetically.
* **Categories (PDAT-029).** An entry's category follows its function's kind: terminal strip, terminal, cable or
  shield, plug, pin, busbar, busbar connection point or connection; anything else counts as *others*.
  * Project settings include each category or leave it out, all included by default. The same `bom::Include`
    filters the parts list and the summarized parts list, so the navigator and the reports agree.
  * *Combine parts of a device* makes a device's references of one part one entry with the quantities added up,
    for example a strip's terminals.
* **Editing goes through the part references.**
  * *Exchange* replaces a device's rows through its Parts rows (`set_rows`). Device protection therefore holds,
    and quantities and reference data stay. A project part's reference is replaced as it is.
  * *Project parts* are part references of the project root, marked as added in the bill of materials.
  * *Item numbers* (PDAT-031):
    * numbering gives a start, an increment and a width, optionally sharing a number among entries of one part;
    * a change of a chosen property restarts the numbering;
    * numbers are written to the references;
    * a derived function property, *item number list*, joins a function's item numbers.

* **The navigator** (*Parts*, a dock panel) shows the entries as a list, or as a tree by part number,
  manufacturer, supplier or bill-of-materials group (PDAT-024). It has a find box, and its settings button opens
  the PDAT-029 settings.
  * Its commands are add part, add project part, exchange part, quantity, delete part and renumber item numbers.
  * Double-clicking an entry goes to its device.
  * Parts the project lacks are copied from the parts database first. `AppState::store_missing_parts` does this,
    and every command uses it.
  * Its filter works as in the other navigators, quick input included. The filter tests an entry as
    `bom::tested` builds it: the device's function, the entry's first part reference and the project's copy of
    its part, merged into one object.
  * Each entry's context menu offers the device commands of PDAT-028 and PDAT-034:
    * Go to (graphic), Properties and Properties (global);
    * Place device, through the Place device options;
    * device selection;
    * *Update device data*: the selected parts that are newer in the parts database are copied into the project
      first, then each device takes its first part's data from the project's copy (`transfers`, overwriting);
    * *Synchronize parts data*: the database receives the parts it lacks;
    * Insert into search results;
    * Select in tree. In the other direction, a tree node's *List with preselection* selects the node's entries
      and switches to the list.
  * *Add part* and *Exchange part* open the part chooser. Its toolbar compares parts (PART-032).
  * *Exchange part* preselects the replacement part number of a discontinued part. Check 011002 flags every
    device that uses a discontinued part.
  * *Part properties* edits the selected references together; the part number changes only through Exchange.
  * When the selection changes, the graphical preview shows the parts' images. Go to shows the device's page with
    the device marked.
* **Spares** (FUN-053) are devices none of whose functions is placed. A project setting, on by default, keeps them
  in the bill of materials and the part reports.
* **The device list** (FUN-022, FUN-023):
  * It now uses the shared table, so it remembers its layout and the user adds property columns
    (Configure representation).
  * It has the navigator filter. Entries are tested with their derived values.
  * Export and import choose XML, CSV or text by the file's extension. XML is
    `<device_list><entry part_number number_allowed device_description/>`.
  * *Break down assembly* replaces an assembly's entry with one entry per position. Each new entry is allowed the
    entry's number times the position's quantity, and keeps the entry's description, system part and trades.
    Part selection breaks assemblies down when the user setting *Break up assemblies during part selection* is on.
  * The preview shows the selected entry's part.

## Consequences

* **Phase 7.** Panel-layout part placements do not exist before then. PDAT-025's merge of main-function and
  placement references, and PDAT-026's editing of placed parts, therefore go there. Every device is unplaced
  until then.
* **Phase 6.** Revision markers, the part macro option of Place device, and the device list's project column for
  several open projects come with revisions, macros and multi-project work.
* **Combining in reports.** *Combine parts of a device* applies to the navigator. The part reports output part
  references one per record, as before.
