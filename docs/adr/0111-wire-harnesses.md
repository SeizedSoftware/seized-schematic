# ADR-0111: Wire harnesses and cable units

**Status:** accepted (2026-11-19), refined by ADR-0266 · **Spec:** CAB-070, CAB-071, CAB-075, NEWS-014 (T7.21); CAB-072…074, RPT-016~ (T7.22)
· **Builds on:** ADR-0057 (cables), ADR-0065 (part references), ADR-0106 (functions with a geometry of their own)

## Context

A wire harness and a cable unit group functions, connections and cables that are made and delivered together.

* **Identity.** A harness is identified by a DT plus a wire harness name; a cable unit by a DT plus a cable unit name
  (CAB-070).
* **Definitions.** A *definition* function holds a harness's or unit's data and parts:
  * the first part row is the assembly part;
  * further rows are parts without functions.
* **Membership.** Functions and connections join a harness or unit through their `wire_harness_name` /
  `cable_unit_name` properties.
* **Bills of materials.** "Wire harness assembly parts" and "wire harness component parts" decide whether a harness's
  parts are listed. They are AND-combined with the other part settings.
* **Navigator.** The wire harness navigator lists harnesses and units with their parts and components (CAB-075).
  Renaming a harness renames its components.
* **Cable renumbering (NEWS-014).** Numbering a cable renumbers every device of the cable's DT, so the plugs of a
  prefabricated cable follow.

What exists:

* The definitions "Wire harness definition" and "Cable unit definition", generated with report role cable, so cable
  navigators and reports would take them as cables.
* The catalogue properties `wire_harness_name` and `cable_unit_name`.
* Part placements for harnesses and units.

## Decision

* **A report role of their own.** The two definitions take `ReportRole::Harness`, not cable:
  * they are main functions without connection points that carry parts;
  * cable navigators, reports and routing never see them.
* **Placing (CAB-071).** A definition is placed like a device box (ADR-0106): a function with a rectangle for
  geometry, drawn as its outline and DT. It can also be created unplaced in the harness navigator and placed later.
* **The harness model** (`harness.rs`):
  * `Kind::{Harness, CableUnit}` gives the name key and the definition.
  * A harness is `(kind, name)`. Its definitions are the definition functions of that name, its components the other
    functions and the connections of that name. A definition takes the name of its own `wire_harness_name` /
    `cable_unit_name` property.
  * `harnesses` lists them by kind and name, with definitions and components.
  * `rename` sets the new name on the definitions and every component, in one change list.
* **Bills of materials (CAB-070).** `bom::Include` gains `harness_assembly` and `harness_components`, from two project
  settings, both on by default:
  * A definition's first part is an assembly part, listed only with `harness_assembly`.
  * Its further rows, and the parts of components with a harness or unit name, are component parts, listed only with
    `harness_components`.
  * Both are AND-combined with the category settings, so a cable of a harness is listed only with the cable
    category and the component option.
* **Renumbering (NEWS-014).** `cable_auto::rename` renames, besides the cable's functions and definition points, every
  function whose full DT is the cable's old DT, such as the plugs of a prefabricated cable.
* **The wire harness navigator (CAB-075)** is a dock tab:
  * a tree of harnesses and units, each with its definitions, then its components grouped by the category of their
    function definition;
  * New (an unplaced definition), Rename, Delete (definitions with their placements, after a prompt), Place, go to
    and the property dialogs.
* **The Wire harness / Cable unit tab** of a definition's properties edits its name. The DT, function text and
  engraving text are on the main tab.

### Harness data exchange (T7.22; CAB-072…074, RPT-016~)

* **The exchange file** is JSON (`harness_exchange::File`):
  * the source's name;
  * functions: full DT, function definition key, harness and cable unit names, a deletion mark, and property values as
    text;
  * connections: source and target as full DT plus connection point designation, harness and cable unit names, a
    deletion mark, and property values as text.

  The spec names no format for the harness design tool's file. A documented JSON file is what a tool or a script
  converts to.
* **Synchronisation (CAB-072, CAB-073).** `compare` pairs file items with project items:
  * a function by full DT;
  * a connection by its two ends, in either direction.

  Each row has one status and the actions that status allows; the first is the default:
  * *New*: in the file only; Import or None.
  * *Identical*: None.
  * *Changed*: listing the properties that differ; Change or None, and Delete when the file marks it for deletion.
  * *Invalid*: a connection whose source or target is neither in the project nor a new function of the file; None
    only.
  * *Deleted*: a project item of a harness or cable unit of the file that the file lacks; None or Delete.
* **Applying** writes every row's action in one transaction, whatever the dialog's filters show:
  * imported functions are unplaced functions under the project, imported connections unplaced connections (CON-033);
  * changes set the properties;
  * deletions remove unplaced items, and placed functions with their placement.
* **Export (CAB-074)** writes the functions and connections of the selected harness and cable unit definitions'
  names. With "apply to entire project" it writes all functions with a DT and all connections, and leaves the source
  empty. Into an existing file it asks first:
  * supplement merges by key, the new data winning;
  * overwrite replaces the file.
* **Harness reports (RPT-016~).** The connection list's records carry the connection's harness definition and its
  parts under the form elements `wire_harness`, `wire_harness_part` and `wire_harness_part_reference`.

## Alternatives considered

* *Harness definitions as cables:* reports, routing and the cable navigator would treat them as cables and look for
  connections of their DT, which they do not have.
* *Harness membership by DT:* the spec names harnesses by name, and the components of a harness keep their own DTs.

## Consequences

* Imported harness data are unplaced functions and connections, placed afterwards like any (CON-033).
