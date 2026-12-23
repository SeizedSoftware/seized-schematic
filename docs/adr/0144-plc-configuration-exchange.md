# ADR-0144: PLC configuration exchange

**Status:** accepted (2026-11-20) · **Spec:** PLC-039…049, NEWS-016, TRM-001~, PLC-017~, PLC-024~, PLC-025~,
AUTO-034, API-055 (T9.1–T9.5) · **Builds on:** ADR-0040 (PLC model), ADR-0060 (addressing), ADR-0099 (PLC schematic generation), ADR-0142 (AutomationML in `seized-io`)

## Context

Engineers lay out PLC hardware in Seized Schematic: CPUs, cards, bus ports and I/O points with their addresses. They then
configure the same hardware in a PLC engineering tool. The exchange goes both ways through a neutral file (PLC-039):

* the rack structure with part information;
* the symbol table;
* the network structure.

The two programs hold different views of the hardware. Seized Schematic holds the electrotechnical one, including supply
points. The PLC tools hold a logical one. The importing program fills in what it does not know.

The PLC model is already there (T4.24 and its successors):

* boxes, cards, CPUs, stations, racks and positions;
* bus ports with their bus system, interface, plug, physical and logical network;
* I/O points with addresses, symbolic addresses and data types.

The property catalogue already carries:

* the identification keys: PLC type designation, device description file name, index in file, object description;
* the PLC card name;
* the engineering exchange GUID;
* the *marked for deletion* flag.

The exchange format the spec names is AutomationML following the *AR APC* application recommendation (PLC-044), in
versions 1.0 to 1.4. The vendor tool formats are proprietary and have no public specification.

## Decision

### One exchange model (PLC-039)

* **`plc_exchange::Model` is the configuration project as the exchange sees it:**
  * stations, each with its CPUs and racks;
  * devices: every box whose main function is a PLC card, or that has at least one bus port;
  * per device: its rack, position, card name and identification;
  * per device: its bus ports and active I/O points;
  * networks, physical and logical, with their ports;
  * the symbol table: symbolic address to hardware address, per CPU.
* **It is built from the project** (`Model::build`) for one configuration project and one language. Several placements of
  one function are one device or point. Boxes contribute only their main function.
* **Identification is one of two** (PLC-039):
  * a device description file (without path) with the object description, or with the index in the file for
    AutomationML;
  * else the PLC type designation with the object description.
  * When both are filled, the description file wins and the type designation is not exported.
* **Not exchanged:**
  * points of the categories power supply, card power supply, general and two-point;
  * free function templates;
  * I/O entries from assignment lists.
* **Device sets are not exchanged.** Device sets (bundles) must be split into individually identified devices; the
  checks report one.

### Export checks (PLC-040, PLC-045)

* **The preconditions are check-run messages of the existing *PLC / bus* class**, numbered after 4010. They run in the
  project checks like every other message, and the export runs them first and refuses on an error.
* **Hardware:**
  * the configuration project is set on every related box;
  * main-function boxes are identified;
  * CPU boxes carry the CPU flag and a name;
  * racks are filled; modules carry a rack and a position.
* **Networks:**
  * bus ports are drawn single-line and connected;
  * every port has the fields its bus system requires (the property matrix of PLC-045 as a table in code);
  * all ports of a logical network share one physical network;
  * all ports of a physical network are connected to each other.
* **I/O:** the CPU exists in the configuration project; a point has a symbolic address that is unique in its CPU, and a
  data type.
* **Two corrections, run on request and never during export:**
  * copy a logical network master's physical network name to its slaves;
  * fill empty data types from identifiers.

### GUIDs (PLC-044)

* **Every exchanged device, port and point carries `engineering_exchange_guid` (slot 1, the property being indexed per exchange).** It is assigned on export
  when missing, as a system change, so an export needs an editable project.
* **A GUID is kept** when the object changes or moves.
* **Accessory parts** at positions 2 to 50 get theirs in `part_ref.automation_ml_guid_accessories`. Deleting the
  accessory deletes its GUID, so re-adding it makes a new one.

### AutomationML (PLC-041, PLC-044, PLC-046, NEWS-016)

* **Reader and writer in `seized-io::plc_aml`**, over the exchange model:
  * a CAEX 3.0 instance hierarchy of project, stations, devices, subdevices, ports and points;
  * points and ports as external interfaces;
  * networks as internal links between interfaces;
  * function texts in every project language, the chosen language as the value and the others as additional
    attributes;
  * an *other bus system* (NEWS-016) under its free name.
* **Format versions 1.0 to 1.4 gate the options** (PLC-046):
  * configuration values from 1.1 (PLC-047);
  * drives from 1.2 (PLC-004, PLC-049);
  * bus ports managed at the superior device from 1.4 (PLC-048);
  * port-specific interconnection and accessories in every version.
* **The configuration programs are entries naming a tool and the format versions it reads.** Each writes AutomationML.
  * The classic tool entry writes one file per station, named by the station ID (PLC-041).
  * No proprietary vendor format is written or read, and KNOWN-GAPS says so.
* **Terminal strips** (TRM-001~) are written as devices of the terminal kind with their terminals as points, so the
  receiving tool sees the wiring targets.

### Import (PLC-042, PLC-043)

* **The file is read into the same model, then compared with the project's model for the configuration project:**
  * **Match:** by GUID first, then by identification and card name.
  * **Create** what is missing:
    * as unplaced PLC boxes with a part allocated by type designation, or by description file with index or object
      description;
    * a plain PLC box with a message when no part fits.
  * **Update** what matched.
  * **Mark for deletion** what the file lacks. A check lists those.
  * An empty DT in the file never overwrites a filled one.
* **Connection point designations:**
  * from the matched part's function templates, in template order, for signal points;
  * else `?1…?n` per card.
* **Merging across representation types:** symbolic address, plug and channel designation follow PLC-042's rule, as one
  tested function.
* **The part check** (on request) lists every unknown identification once, and imports nothing.
* **Everything is one undo step.**

### Action and API (AUTO-034, API-055)

`plcservice` exposes the export, the import with `IMPORTMATCH` (by ids or by names) and the existing PLC schematic
generation through the action registry. The API reaches it like every other action.

## Consequences

* The export checks are ordinary check-run messages, so they show in the message management and the check schemes
  without another mechanism.
* Re-importing an exported file is idempotent by GUID. This is the property PLC-044 and API-055 ask for.
* Without files from the PLC tools themselves, the writer follows the AR APC recommendation's public schema. KNOWN-GAPS
  records that the files are not verified against those tools.
