# Function Definition Taxonomy, Report Form Elements and Parts Exchange Format

## Overview
This section is the reference data model for three closely related catalogues of Seized Schematic:

1. **Function definition taxonomy.** Every logical function in a project (a coil, a terminal, a valve, a pump, a PLC connection point, a container ...) is classified by exactly one *function definition*. Definitions are arranged in a five-level tree: discipline, area, category, group, definition. The definition decides how many connection points a function has and how they behave, which symbols are offered, which attributes are pre-filled and how the function appears in reports.
2. **Report form elements.** Each report or form type (parts list, terminal diagram, plug diagram, pre-planning overview ...) can place a fixed set of data elements. For each element the model records whether it repeats as numbered rows (indexed) and whether it may sit in the form header.
3. **Parts exchange format.** An XML dialect used to import and export the parts database: parts, variants, accessories, function templates, connection point patterns, drilling patterns, 3D layout items, safety values, addresses and property definitions, plus the selection lists (product groups, unit groups) the attribute values draw from.

Other areas of the specification consume this model as follows: dialogs for function and part selection read the taxonomy to filter choices and to present the tree; the parts database editor and the part-selection dialogs read the part property keys; report generators use the form element catalogue to offer placeholders in the form designer; the scripting API and the import/export tooling address everything by the lower_snake_case keys defined here; and filters, sort orders and navigators use the same keys as column identifiers.

## Conventions
**Value types.** The tables use these types.

| Type | Meaning |
|---|---|
| text | Plain Unicode string, no language variants. |
| ml_text | Multilingual text: one string per language tag. In the exchange format it is written as `language-tag=text` pairs separated by semicolons, for example `en-US=Contactor;de-DE=Schuetz`. A literal semicolon inside a text is doubled. |
| integer | Whole number; an empty value equals zero. |
| decimal | Floating-point number with a period as decimal separator; empty equals zero. |
| boolean | Written as `1` (true) or `0` (false); an empty value equals false. |
| quantity | Value with unit, written as number, space, unit symbol (for example `2.5 mm2`). The unit must belong to the property's unit group; a bare number means the group's base unit. |
| coordinate | Decimal number measured in the package's declared length unit. |
| datetime | Instant stored as seconds since the Unix epoch in UTC. |
| enum | Whole-number key drawn from a named selection list; in the exchange format the list entry's key is written. |
| text_list / ml_text_list | Several texts joined by a tab character. |

**Unit groups.** A quantity property names a unit group (length, voltage, pressure ...); the groups and their units are listed in FDEF-099 below. A group value of `any` means the property accepts a value with a unit from any group.

**Indexed properties.** A property marked `×N` exists in N numbered slots (slot 1 to N). In the exchange format the slot number is appended to the key with a hyphen (`external_document-3`). A property marked `×n` has an open-ended number of slots created on demand. Where the key below omits the number and the type is a repeated family (for example PLC sub-devices), the family is flagged as indexed and the slot number sits where the number sat in the engineering name.

**Read-only / computed.** Properties marked `computed` are maintained by Seized Schematic (timestamps, authorship, unique ids). They are written on export and ignored on import unless the import mode is *restore*.

**Key naming.** Keys are lower_snake_case, unique inside their object class, derived from the English display name. Object classes are named by the exchange element or by the form type. Sub-objects in form element tables are joined with a dot. Where two display names collapse to the same key, the second receives the suffix `_2`.

**Branding.** Names that referred to a specific vendor product in older material are replaced by neutral wording (for example "3D panel layout").

**Deprecated entries.** A function definition marked `[deprecated]` must still be loaded and honoured for existing projects but must not be offered when placing new functions.

## Requirements
### FDEF-001 Function definition record and hierarchy `[core]`
**Shall:** Seized Schematic shall store every function definition as a record in a five-level tree (discipline, area, category, group, definition) and shall let each function in a project reference exactly one definition. The definition shall act as the default source for the function's connection point logic, its symbol selection and its behaviour in reports.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `discipline` | Engineering discipline the definition belongs to | enum | - | - | - |
| `area` | Domain inside the discipline, such as coils or motors | enum | - | - | - |
| `category` | Device family inside the area | enum | - | - | - |
| `group` | Variant family inside the category, often by connection point count | enum | - | - | - |
| `definition` | Leaf entry that a function actually references | enum | - | - | - |
| `definition_key` | Stable lower_snake_case identifier of the leaf, unique within its group | text | - | - | computed |
| `display_name` | Localised name shown in dialogs and reports | ml_text | - | - | - |
| `connection_point_count` | Fixed number of connection points, or open when the group allows any | integer | - | - | - |
| `connection_point_pattern` | Rules assigning designations, roles and order to connection points | text | - | - | - |
| `default_symbol` | Symbol offered by default when the function is placed | text | - | - | - |
| `report_role` | How the function is listed in terminal, plug, PLC, cable and device reports | enum | - | - | - |
| `can_be_main_function` | Whether a function of this kind may head a device | boolean | - | - | - |
| `deprecated` | Entry kept for old projects but hidden when placing new functions | boolean | - | - | - |

What a definition governs:

| aspect | effect |
|---|---|
| Connection point logic | Number, order, designation scheme and role (coil, make, break, power, signal) of the connection points created with the function. |
| Symbol choice | Which symbols and symbol variants are proposed during placement and which are accepted when the symbol is swapped. |
| Reports | Whether the function counts as terminal, plug pin, PLC point, cable core, contact or device box, and into which report sections it flows. |
| Defaults | Which technical properties are pre-filled and which part-selection filters are applied when a part is assigned. |
| Cross-references | Which functions may be paired (coil with contacts, source with target) in contact mirrors and path cross-references. |
| Part matching | A function template in a part names a definition; only functions of that definition (or any definition of the same group, if the template leaves the leaf empty) can adopt the part. |
**Acceptance:** A function placed from any listed definition reproduces that definition's connection point count, offers its default symbol and appears in the matching report sections.
### FDEF-002 Discipline and area index `[core]`
**Shall:** Seized Schematic shall ship the taxonomy summarised below with all five disciplines and shall allow users to extend the tree with company-specific categories, groups and definitions that are stored in the project or in a user library and never overwrite shipped entries.
**Details:**
| discipline | key | areas | categories | groups | definitions |
|---|---|---|---|---|---|
| General | `general` | 1 | 12 | 16 | 67 |
| Electrical engineering | `electrical_engineering` | 14 | 66 | 287 | 688 |
| Fluid power | `fluid_power` | 11 | 33 | 135 | 311 |
| Process engineering | `process_engineering` | 14 | 49 | 171 | 223 |
| Mechanics | `mechanics` | 4 | 15 | 37 | 69 |
**Acceptance:** The five disciplines load with exactly the area, category, group and definition counts shown, and user additions appear beside them without altering them.
### FDEF-003 Function definitions: General / General special functions `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "General special functions" of the discipline "General" (67 definitions). Keys derive from the names by lower_snake_case conversion (discipline `general`, area `general_special_functions`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Connection | 19 | Connection definition | (1) Connection, general; (2) Conductor / wire; (3) Internal jumper; (4) Jumper; (5) Saddle jumper; (6) Insertable jumper; (7) Wire jumper; (8) Direct connection; (9) Optical fiber; (10) Transmission path; (11) Non-electrical connection; (12) Functional connection (software); (13) Tube; (14) Pipe; (15) Internal; (16) Process engineering; (17) Switching jumper; (18) Phase busbar connection; (19) Hose |
| Change-over contact hook | 4 | Change-over contact hook, 1 connection point | (1) Change-over contact hook, NC contact (three-path) [deprecated]; (2) Change-over contact, center (three-path) [deprecated]; (3) Change-over contact hook, NO contact (three-path) [deprecated]; (4) Change-over contact hook, NO contact (two-path) [deprecated] |
| Additional coil connection point | 1 | Additional coil connection point, 1 connection point | (1) Additional coil connection point, 1 connection point [deprecated] |
| Additional coil connection point | 1 | Additional coil connection point, 2 connection points | (1) Additional coil connection point, 2 connection points [deprecated] |
| Mounting panel | 1 | Mounting panel | (1) Mounting panel |
| Part placement | 18 | Part placement | (1) Part placement, general device; (2) Part placement, terminal strip; (3) Part placement, terminal; (4) Part placement, plug (male / female pin); (5) Part placement, plug (female pin); (6) Part placement, plug (male pin); (7) Part placement, PLC card; (8) Part placement, general fluid device; (9) Part placement, fluid distributor; (10) Part placement, busbar; (11) Part placement, device box; (12) Part placement, cable; (13) Part placement, pin (male / female pin); (14) Part placement, pin (female pin); (15) Part placement, pin (male pin); (16) Part placement, busbar connection; (17) Part placement, wire harness; (18) Part placement, cable unit |
| Functional function (software) | 1 | Graphic | (1) Graphic |
| Functional function (software) | 1 | Functional function (software), variable | (1) Functional function (software) |
| Part definition | 1 | Part definition | (1) Part definition point |
| Functional placement | 4 | Functional placement | (1) Functional placement, general device; (2) Functional placement, general fluid device; (3) Functional placement, mechanical devices; (4) Functional placement, process-engineering devices |
| Insulated wire termination | 10 | Insulated wire termination | (1) Insulated wire termination, general device; (2) Insulated wire termination, terminal strip; (3) Insulated wire termination, plug (male / female pin); (4) Insulated wire termination, PLC card; (5) Insulated wire termination, general fluid device; (6) Insulated wire termination, fluid distributor; (7) Insulated wire termination, busbar; (8) Insulated wire termination, device box; (9) Insulated wire termination, plug (male pin); (10) Insulated wire termination, plug (female pin) |
| Topology routing track | 2 | Topology routing point | (1) Topology routing point; (2) Topology structure routing point |
| Topology routing track | 1 | Topology routing path | (1) Topology routing path |
| Topology routing track | 1 | Topology partial routing path | (1) Topology partial routing path |
| Wire harness | 1 | Wire harness | (1) Wire harness definition |
| Cable unit | 1 | Cable unit | (1) Cable unit definition |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "General", area "General special functions", its category and group.
### FDEF-004 Function definitions: Electrical engineering / Terminals and plugs `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Terminals and plugs" of the discipline "Electrical engineering" (191 definitions). Keys derive from the names by lower_snake_case conversion (discipline `electrical_engineering`, area `terminals_and_plugs`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Terminal | 39 | Terminal, 2 connection points (do not use anymore) | (1) Terminal, general [deprecated]; (2) Feed-through terminal, 2 targets [deprecated]; (3) Feed-through terminal, 2 targets, saddle-jumper type [deprecated]; (4) Feed-through terminal, 3 targets [deprecated]; (5) Feed-through terminal, 3 targets, saddle-jumper type [deprecated]; (6) Feed-through terminal, 4 targets [deprecated]; (7) Feed-through terminal, 4 targets, saddle-jumper type [deprecated]; (8) N-feed-through terminal, 2 targets, saddle-jumper type [deprecated]; (9) N isolating terminal, 1 target, saddle-jumper type [deprecated]; (10) N-feed-through terminal, 4 targets, saddle-jumper type [deprecated]; (11) N isolating terminal, 4 targets, with 2*N [deprecated]; (12) PE isolating terminal, 4 targets, with 2*PE [deprecated]; (13) PE terminal, 2 targets [deprecated]; (14) PE terminal, 4 targets [deprecated]; (15) PE for actuator terminal, 2 targets [deprecated]; (16) N for actuator terminal, 2 targets, saddle-jumper type [deprecated]; (17) ~ for actuator terminal, 2 targets, saddle-jumper type [deprecated]; (18) + for actuator terminal, 2 targets, saddle-jumper type [deprecated]; (19) - for actuator terminal, 2 targets, saddle-jumper type [deprecated]; (20) Terminal / plug adapter, 2 targets, saddle-jumper type [deprecated]; (21) Terminal conn. point / plug adapter, 2 targets, saddle-jumper type [deprecated]; (22) Two-wire initiator, actuator terminal, 2 targets [deprecated]; (23) Two-wire initiator, actuator terminal, 3 targets [deprecated]; (24) Two-wire initiator, actuator terminal, 2 (4) targets [deprecated]; (25) Three-wire initiator, actuator terminal, 2 (3) targets [deprecated]; (26) Three-wire initiator, actuator terminal, 2 (4) targets [deprecated]; (27) Three-wire initiator, actuator terminal, 2 (5) targets [deprecated]; (28) Isolating terminal, 2 targets [deprecated]; (29) LED terminal [deprecated]; (30) Fused terminal, 2 targets [deprecated]; (31) Diode component / multipath terminal, 2 targets [deprecated]; (32) Following terminal [deprecated]; (33) Fused terminal with LED, 4 [deprecated]; (34) Isolating terminal, 4 targets [deprecated]; (35) N-feed-through terminal, 3 targets, saddle-jumper type [deprecated]; (36) PE terminal, 3 targets [deprecated]; (37) SH feed-through terminal, 2 targets, saddle-jumper type [deprecated]; (38) SH for actuator terminal, 2 targets, saddle-jumper type [deprecated]; (39) SH isolating terminal, 1 target, saddle-jumper type [deprecated] |
| Terminal | 5 | Terminals, 1 connection point | (1) Terminal, general, 1 connection point; (2) Terminal, 1 connection point; (3) N-terminal, 1 connection point; (4) PE terminal, 1 connection point; (5) SH terminal, 1 connection point |
| Terminal | 5 | Terminals with saddle jumper, 1 connection point | (1) Terminal, general, with saddle jumper, 1 connection point; (2) Terminal with saddle jumper, 1 connection point; (3) N-terminal with saddle jumper, 1 connection point; (4) PE terminal with rail contact, 1 connection points; (5) SH terminal with saddle jumper, 1 connection point |
| Terminal | 5 | Terminals, 2 connection points | (1) Terminal, general, 2 connection points; (2) Terminal, 2 connection points; (3) N-terminal, 2 connection points; (4) PE terminal, 2 connection points; (5) SH terminal, 2 connection points |
| Terminal | 5 | Terminals with saddle jumper, 2 connection points | (1) Terminal, general, with saddle jumper, 2 connection points; (2) Terminal with saddle jumper, 2 connection points; (3) N-terminal with saddle jumper, 2 connection points; (4) PE terminal with rail contact, 2 connection points; (5) SH terminal with saddle jumper, 2 connection points |
| Terminal | 5 | Terminals, 3 connection points | (1) Terminal, general, 3 connection points; (2) Terminal, 3 connection points; (3) N-terminal, 3 connection points; (4) PE terminal, 3 connection points; (5) SH terminal, 3 connection points |
| Terminal | 5 | Terminals with saddle jumper, 3 connection points | (1) Terminal, general, with saddle jumper, 3 connection points; (2) Terminal with saddle jumper, 3 connection points; (3) N-terminal with saddle jumper, 3 connection points; (4) PE terminal with rail contact, 3 connection points; (5) SH terminal with saddle jumper, 3 connection points |
| Terminal | 5 | Terminals, 4 connection points | (1) Terminal, general, 4 connection points; (2) Terminal, 4 connection points; (3) N-terminal, 4 connection points; (4) PE terminal, 4 connection points; (5) SH terminal, 4 connection points |
| Terminal | 5 | Terminals with saddle jumper, 4 connection points | (1) Terminal, general, with saddle jumper, 4 connection points; (2) Terminal with saddle jumper, 4 connection points; (3) N-terminal with saddle jumper, 4 connection points; (4) PE terminal with rail contact, 4 connection points; (5) SH terminal with saddle jumper, 4 connection points |
| Terminal | 5 | Terminals, 6 connection points | (1) Terminal, general, 6 connection points; (2) Terminal, 6 connection points; (3) N-terminal, 6 connection points; (4) PE terminal, 6 connection points; (5) SH terminal, 6 connection points |
| Terminal | 5 | Terminals with saddle jumper, 6 connection points | (1) Terminal, general, with saddle jumper, 6 connection points; (2) Terminal with saddle jumper, 6 connection points; (3) N-terminal with saddle jumper, 6 connection points; (4) PE terminal with rail contact, 6 connection points; (5) SH terminal with saddle jumper, 6 connection points |
| Terminal | 5 | Terminals, 8 connection points | (1) Terminal, general, 8 connection points; (2) Terminal, 8 connection points; (3) N-terminal, 8 connection points; (4) PE terminal, 8 connection points; (5) SH terminal, 8 connection points |
| Terminal | 5 | Terminals with saddle jumper, 8 connection points | (1) Terminal, general, with saddle jumper, 8 connection points; (2) Terminal with saddle jumper, 8 connection points; (3) N-terminal with saddle jumper, 8 connection points; (4) PE terminal with rail contact, 8 connection points; (5) SH terminal with saddle jumper, 8 connection points |
| Terminal | 5 | Terminals, 5 connection points | (1) Terminal, general, 5 connection points; (2) Terminal, 5 connection points; (3) N-terminal, 5 connection points; (4) PE terminal, 5 connection points; (5) SH terminal, 5 connection points |
| Terminal | 5 | Terminals with saddle jumper, 5 connection points | (1) Terminal, general, with saddle jumper, 5 connection points; (2) Terminal with saddle jumper, 5 connection points; (3) N-terminal with saddle jumper, 5 connection points; (4) PE terminal with rail contact, 5 connection points; (5) SH terminal with saddle jumper, 5 connection points |
| Terminal | 5 | Terminals, 7 connection points | (1) Terminal, general, 7 connection points; (2) Terminal, 7 connection points; (3) N-terminal, 7 connection points; (4) PE terminal, 7 connection points; (5) SH terminal, 7 connection points |
| Terminal | 5 | Terminals with saddle jumper, 7 connection points | (1) Terminal, general, with saddle jumper, 7 connection points; (2) Terminal with saddle jumper, 7 connection points; (3) N-terminal with saddle jumper, 7 connection points; (4) PE terminal with rail contact, 7 connection points; (5) SH terminal with saddle jumper, 7 connection points |
| Terminal | 5 | Terminals, 9 connection points | (1) Terminal, general, 9 connection points; (2) Terminal, 9 connection points; (3) N-terminal, 9 connection points; (4) PE terminal, 9 connection points; (5) SH terminal, 9 connection points |
| Terminal | 5 | Terminals with saddle jumper, 9 connection points | (1) Terminal, general, with saddle jumper, 9 connection points; (2) Terminal with saddle jumper, 9 connection points; (3) N-terminal with saddle jumper, 9 connection points; (4) PE terminal with rail contact, 9 connection points; (5) SH terminal with saddle jumper, 9 connection points |
| Terminal | 1 | Graphic | (1) Graphic |
| Terminal | 4 | Terminal, variable | (1) Terminal, variable; (2) N-terminal, variable; (3) PE terminal, variable; (4) SH terminal, variable |
| Pin | 14 | Pin, 2 connection points | (1) Pin, general; (2) Male and female pin; (3) PE male and female pin; (4) Terminal / plug-in adapter male and female pin; (5) Male pin, 2 connection points; (6) Female pin, 2 connection points; (7) PE male pin, 2 connection points; (8) PE female pin, 2 connection points; (9) N male and female pin; (10) N male pin, 2 connection points; (11) N female pin, 2 connection points; (12) SH male and female pin; (13) SH male pin, 2 connection points; (14) SH female pin, 2 connection points |
| Pin | 1 | Graphic | (1) Graphic |
| Pin | 3 | Pin, variable | (1) Pin, variable; (2) Male pin, variable; (3) Female pin, variable |
| Terminal strip definition | 1 | Terminal strip definition | (1) Terminal strip definition |
| Plug definition | 3 | Plug definition | (1) Plug definition for male and female pins; (2) Plug definition for male pins; (3) Plug definition for female pins |
| Isolating terminal | 1 | Isolating terminal, 2 connection points | (1) Isolating terminal, 2 connection points |
| Isolating terminal | 1 | Isolating terminal, 3 connection points | (1) Isolating terminal, 3 connection points |
| Isolating terminal | 1 | Isolating terminal, 4 connection points | (1) Isolating terminal, 4 connection points |
| Isolating terminal | 1 | Graphic | (1) Graphic |
| Isolating terminal | 1 | Isolating terminal, variable | (1) Isolating terminal, variable |
| Terminal accessories | 5 | Terminal accessories | (1) General; (2) End angle; (3) Partition; (4) Terminator; (5) Cover |
| Female receptacle | 2 | Female receptacle, 2 connection points | (1) Female receptacle, general, 2 connection points; (2) Female receptacle without PE, 2 connection points |
| Female receptacle | 3 | Female receptacle, 3 connection points | (1) Female receptacle, general, 3 connection points; (2) Female receptacle with PE, 3 connection points; (3) Female receptacle without PE, 3 connection points |
| Female receptacle | 3 | Female receptacle, 4 connection points | (1) Female receptacle, general, 4 connection points; (2) Female receptacle with PE, 4 connection points; (3) Female receptacle without PE, 4 connection points |
| Female receptacle | 2 | Female receptacle, 5 connection points | (1) Female receptacle, general, 5 connection points; (2) Female receptacle with PE, 5 connection points |
| Female receptacle | 2 | Plugs, 2 connection points | (1) Plug, general, 2 connection points; (2) Plug without PE, 2 connection points |
| Female receptacle | 3 | Plugs, 3 connection points | (1) Plug, general, 3 connection points; (2) Plug with PE, 3 connection points; (3) Plug without PE, 3 connection points |
| Female receptacle | 3 | Plugs, 4 connection points | (1) Plug, general, 4 connection points; (2) Plug with PE, 4 connection points; (3) Plug without PE, 4 connection points |
| Female receptacle | 2 | Plugs, 5 connection points | (1) Plug, general, 5 connection points; (2) Plug with PE, 5 connection points |
| Female receptacle | 1 | Graphic | (1) Graphic |
| Female receptacle | 4 | Female receptacle / plug, variable | (1) Female receptacle with PE, variable; (2) Female receptacle, variable; (3) Plug with PE, variable; (4) Plug, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Electrical engineering", area "Terminals and plugs", its category and group.
### FDEF-005 Function definitions: Electrical engineering / Coils, contacts, and protective circuits `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Coils, contacts, and protective circuits" of the discipline "Electrical engineering" (98 definitions). Keys derive from the names by lower_snake_case conversion (discipline `electrical_engineering`, area `coils_contacts_and_protective_circuits`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Coil | 11 | Coil, 2 connection points | (1) Coil, general; (2) Coil for power contactor; (3) Coil, with pick-up delay; (4) Coil with drop-out delay; (5) Coil, with pick-up and drop-out delay; (6) Coil, clock generator; (7) Coil, AC; (8) Coil, remanent relay; (9) Coil, multi-function relay; (10) Current circuit breaker; (11) Coil for auxiliary relay |
| Coil | 8 | Coil with special drive, 3 connection points | (1) Coil, general, 3 connection points; (2) Coil, 3 connection points; (3) Coil, with pick-up delay, 3 connection points; (4) Coil, with drop-out delay, 3 connection points; (5) Coil, with pick-up/drop-out delay, 3 conn. points; (6) Clock generator, 3 connection points; (7) Remanent relay, 3 connection points; (8) Multi-function relay, 3 connection points |
| Coil | 8 | Coil with special drive, 4 connection points | (1) Coil, general, 4 connection points; (2) Coil, 4 connection points; (3) Coil, with pick-up delay, 4 connection points; (4) Coil, with drop-out delay, 4 connection points; (5) Coil, with pick-up/drop-out delay, 4 conn. points; (6) Clock generator, 4 connection points; (7) Remanent relay, 4 connection points; (8) Multi-function relay, 4 connection points |
| Coil | 1 | Graphic | (1) Graphic |
| Coil | 1 | Coil, variable | (1) Coil, variable |
| NO contact | 15 | NO contact, 2 connection points | (1) NO contact, general; (2) NO contact [deprecated]; (3) NO auxiliary contact; (4) Power NO contact; (5) Multi-function NO contact; (6) NO contact, with delayed closing; (7) NO contact, with delayed opening; (8) NO contact, leading; (9) NO contact, late break; (10) NO contact, with delayed closing and opening; (11) NO contact, momentary contact make, right; (12) NO contact, momentary contact make, left; (13) NO contact, momentary contact make, right and left; (14) NO contact with spring return; (15) NO contact, thermal release |
| NO contact | 2 | Double NO contact, 4 connection points | (1) Double NO contact, general; (2) Duplicate NO contact |
| NO contact | 2 | Triple NO contact, 6 connection points | (1) Triple NO contact, general; (2) Triple NO contact |
| NO contact | 1 | Graphic | (1) Graphic |
| NO contact | 1 | NO contact, variable | (1) NO contact, variable |
| NC contact | 16 | NC contact, 2 connection points | (1) NC contact, general; (2) NC contact [deprecated]; (3) NC auxiliary contact; (4) Power NC contact; (5) Multi-function NC contact; (6) NC contact, with delayed closing; (7) NC contact, with delayed opening; (8) NC contact, leading; (9) NC contact, late break; (10) NC contact, with delayed closing and opening; (11) NC contact, momentary contact make, right; (12) NC contact, momentary contact make, left; (13) NC contact, momentary contact make, right and left; (14) NC contact with spring return; (15) NC contact, thermal release; (16) Change-over contact, NC contact (two-path) [deprecated] |
| NC contact | 2 | Double NC contact, 4 connection points | (1) Double NC contact, general; (2) Double NC contact |
| NC contact | 2 | Triple NC contact, 6 connection points | (1) Triple NC contact, general; (2) Triple NC contact |
| NC contact | 1 | Graphic | (1) Graphic |
| NC contact | 1 | NC contact, variable | (1) NC contact, variable |
| Change-over contact | 16 | Change-over contact, 3 connection points | (1) Change-over contact, general; (2) Change-over contact [deprecated]; (3) Change-over auxiliary contact; (4) Power change-over contact; (5) Multi-function change-over contact; (6) Change-over contact, off-delay; (7) Change-over contact, on-delay; (8) Change-over contact, leading; (9) Change-over contact, late break; (10) Change-over contact, on- and off-delay; (11) Change-over contact, momentary contact make, right; (12) Change-over contact, momentary contact make, left; (13) Change-over contact, momentary contact make, right and left; (14) Change-over contact with spring return; (15) Change-over contact, thermal release; (16) Change-over contact, leading and late break |
| Change-over contact | 1 | Graphic | (1) Graphic |
| Change-over contact | 1 | Change-over contact, variable | (1) Change-over contact, variable |
| Protective circuit | 6 | Protective circuit, 2 connection points | (1) Protective circuit, general; (2) Protective circuit; (3) Protective circuit, diode; (4) Protective circuit, diode with zener diode; (5) Protective circuit, RC network; (6) Protective circuit, varistor |
| Protective circuit | 1 | Graphic | (1) Graphic |
| Protective circuit | 1 | Protective circuit, variable | (1) Protective circuit, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Electrical engineering", area "Coils, contacts, and protective circuits", its category and group.
### FDEF-006 Function definitions: Electrical engineering / PLC / bus `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "PLC / bus" of the discipline "Electrical engineering" (40 definitions). Keys derive from the names by lower_snake_case conversion (discipline `electrical_engineering`, area `plc_bus`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| PLC connection point | 6 | PLC connection point, I / O, 1 connection point | (1) PLC connection point, general; (2) PLC connection point, DI; (3) PLC connection point, DO; (4) PLC connection point, AI; (5) PLC connection point, AO; (6) PLC connection point, multifunction |
| PLC connection point | 8 | PLC connection point, card power supply, 1 connection point | (1) PLC conn. point, PLC CPS (undefined); (2) PLC conn. point, PLC CPS (L); (3) PLC conn. point, PLC CPS (N); (4) PLC conn. point, PLC CPS (PE); (5) PLC conn. point, PLC CPS (+); (6) PLC conn. point, PLC CPS (M); (7) PLC conn. point, PLC CPS (-); (8) PLC conn. point, PLC CPS (SH) |
| PLC connection point | 8 | PLC connection point, power supply, 1 connection point | (1) PLC connection point, PLC PS (undefined); (2) PLC connection point, PLC PS (L); (3) PLC connection point, PLC PS (N); (4) PLC connection point, PLC PS (PE); (5) PLC connection point, PLC PS (+); (6) PLC connection point, PLC PS (M); (7) PLC connection point, PLC PS (-); (8) PLC connection point, PLC PS (SH) |
| PLC connection point | 6 | PLC connection point, network / bus cable | (1) Network / bus cable connection, general; (2) Network / bus cable connection point, source [deprecated]; (3) Network / bus cable connection point, input [deprecated]; (4) Network / bus cable connection point, output [deprecated]; (5) Network / bus cable connection, switch connection; (6) Network / bus cable connection point, target [deprecated] |
| PLC connection point | 2 | PLC connection point, network / bus cable, 2 connection points | (1) Network / bus cable connection, general; (2) Network / bus cable connection, throughput |
| PLC connection point | 1 | PLC connection point, 2 connection points | (1) PLC connection point, general, 2 connection points |
| PLC connection point | 1 | PLC connection point, internal | (1) PLC connection point, internal, general |
| PLC connection point | 1 | Graphic | (1) Graphic |
| PLC connection point | 6 | PLC connection point, variable | (1) PLC connection point, general, variable; (2) PLC connection point, variable; (3) PLC connection point, variable, DI; (4) PLC connection point, variable, DO; (5) PLC connection point, variable, AI; (6) PLC connection point, variable, AO |
| PLC box | 1 | PLC box | (1) PLC box |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Electrical engineering", area "PLC / bus", its category and group.
### FDEF-007 Function definitions: Electrical engineering / Cable / Antenna `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Cable / Antenna" of the discipline "Electrical engineering" (3 definitions). Keys derive from the names by lower_snake_case conversion (discipline `electrical_engineering`, area `cable_antenna`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Cable | 1 | Cable | (1) Cable definition |
| Shield | 1 | Shield | (1) Shield, Cable definition |
| Antenna | 1 | Antenna | (1) Antenna |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Electrical engineering", area "Cable / Antenna", its category and group.
### FDEF-008 Function definitions: Electrical engineering / Protection device `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Protection device" of the discipline "Electrical engineering" (55 definitions). Keys derive from the names by lower_snake_case conversion (discipline `electrical_engineering`, area `protection_device`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Safety fuse | 3 | Single safety fuse | (1) Safety fuse, general; (2) Safety fuse; (3) Fused disconnect switch, single |
| Safety fuse | 3 | Double safety fuse | (1) Double safety fuse, general; (2) Double safety fuse; (3) Fused disconnect switch, double |
| Safety fuse | 3 | Triple safety fuse | (1) Triple safety fuse, general; (2) Triple safety fuse; (3) Fused disconnect switch, triple |
| Safety fuse | 3 | Quadruple safety fuse | (1) Quadruple safety fuse, general; (2) Quadruple safety fuse; (3) Fused disconnect switch, quadruple |
| Safety fuse | 1 | Graphic | (1) Graphic |
| Safety fuse | 1 | Safety fuse, variable | (1) Safety fuse, variable |
| Circuit breaker | 1 | Single circuit breaker | (1) Circuit breaker |
| Circuit breaker | 1 | Double circuit-breaker | (1) Double circuit breaker |
| Circuit breaker | 1 | Triple circuit breaker | (1) Triple circuit breaker |
| Circuit breaker | 1 | Quadruple circuit-breaker | (1) Quadruple circuit-breaker |
| Circuit breaker | 1 | Graphic | (1) Graphic |
| Circuit breaker | 1 | Circuit breaker, variable | (1) Circuit breaker, variable |
| Motor overload switch | 1 | Motor overload switch, 6 connection points | (1) Motor overload switch three-pole |
| Motor overload switch | 1 | Motor overload switch, 8 connection points | (1) Motor overload switch, four-pole |
| Motor overload switch | 1 | Motor overload switch, 2 connection points | (1) Motor overload switch one-pole |
| Motor overload switch | 1 | Motor overload switch, 4 connection points | (1) Motor overload switch, two-pole |
| Motor overload switch | 1 | Graphic | (1) Graphic |
| Motor overload switch | 1 | Motor overload switch, variable | (1) Motor overload switch, variable |
| Overload | 1 | Thermal release, 6 connection points | (1) Thermal release (bimetal relay) |
| Overload | 1 | Thermal release, 8 connection points | (1) Thermal release (bimetal relay), four-pole |
| Overload | 1 | Graphic | (1) Graphic |
| Overload | 1 | Overload, variable | (1) Overload, variable |
| Ground fault current circuit-breaker | 1 | Ground fault current circuit breakers, 4 connection points | (1) Ground fault current circuit breaker, two-pole |
| Ground fault current circuit-breaker | 1 | Ground fault current circuit breakers, 8 connection points | (1) Ground fault current circuit breaker, four-pole |
| Ground fault current circuit-breaker | 1 | Ground fault current circuit breakers, 6 connection points | (1) Ground fault current circuit breaker, three-pole |
| Ground fault current circuit-breaker | 1 | Graphic | (1) Graphic |
| Ground fault current circuit-breaker | 1 | Ground fault current circuit breakers, variable | (1) Ground fault current circuit breakers, variable |
| Ground fault voltage circuit-breaker | 2 | Shunt releases, 2 connection points | (1) Undervoltage release; (2) Overvoltage release |
| Ground fault voltage circuit-breaker | 1 | Graphic | (1) Graphic |
| Ground fault voltage circuit-breaker | 1 | Ground fault voltage circuit breakers, variable | (1) Ground fault voltage circuit breakers, variable |
| Safety switch | 1 | Safety switch, 2 connection points | (1) Safety switch, single-pole |
| Safety switch | 1 | Safety switch, 4 connection points | (1) Safety switch, two-pole |
| Safety switch | 1 | Safety switch, 6 connection points | (1) Safety switch, three-pole |
| Safety switch | 1 | Safety switch, 8 connection points | (1) Safety switch, four-pole |
| Safety switch | 1 | Graphic | (1) Graphic |
| Safety switch | 1 | Safety switch, variable | (1) Safety switch, variable |
| Surge suppressor | 1 | Surge suppressor, 2 connection points | (1) Surge suppressor, single-pole |
| Surge suppressor | 1 | Surge suppressor, 3 connection points | (1) Surge suppressor, two-pole, 3 connection points |
| Surge suppressor | 2 | Surge suppressor, 4 connection points | (1) Surge suppressor, two-pole, 4 connection points; (2) Surge suppressor, three-pole, 4 connection points |
| Surge suppressor | 1 | Surge suppressor, 5 connection points | (1) Surge suppressor, four-pole, 5 connection points |
| Surge suppressor | 1 | Surge suppressor, 6 connection points | (1) Surge suppressor, three-pole, 6 connection points |
| Surge suppressor | 1 | Surge suppressor, 8 connection points | (1) Surge suppressor, four-pole, 8 connection points |
| Surge suppressor | 1 | Graphic | (1) Graphic |
| Surge suppressor | 2 | Surge suppressor, variable | (1) Surge suppressor, variable; (2) Surge suppressor with PE, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Electrical engineering", area "Protection device", its category and group.
### FDEF-009 Function definitions: Electrical engineering / Sensor, switch, and pushbutton `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Sensor, switch, and pushbutton" of the discipline "Electrical engineering" (102 definitions). Keys derive from the names by lower_snake_case conversion (discipline `electrical_engineering`, area `sensor_switch_and_pushbutton`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Switch / pushbutton | 4 | Switch / pushbutton, NO contact, 2 connection points | (1) Switch / pushbutton, general, NO contact; (2) Switch, NO contact; (3) Pushbutton, NO contact; (4) Pushbutton with latching position, NO |
| Switch / pushbutton | 4 | Switch / pushbutton, NC contact, 2 connection points | (1) Switch / pushbutton, general, NC contact; (2) Switch, NC contact; (3) Pushbutton, NC contact; (4) Pushbutton with latching position, NC |
| Switch / pushbutton | 3 | Switch / pushbutton, change-over contact, 3 connection points | (1) Switch / pushbutton, general, change-over contact; (2) Switch, change-over contact; (3) Pushbutton, change-over contact |
| Switch / pushbutton | 3 | Double switch / pushbutton, 4 connection points | (1) Switch, double NO contact; (2) Switch, double NC contact; (3) Switch, NO-NC combination |
| Switch / pushbutton | 2 | Triple switch / pushbutton, 6 connection points | (1) Switch, triple NO contact; (2) Switch, triple NC contact |
| Switch / pushbutton | 2 | Quadruple switch / pushbutton, 8 connection points | (1) Switch, quadruple NO contact; (2) Switch, quadruple NC contact |
| Switch / pushbutton | 1 | Graphic | (1) Graphic |
| Switch / pushbutton | 1 | Switch / pushbutton, variable | (1) Switch, variable |
| Limit switch, mechanical | 1 | Limit switch, NO contact, 2 connection points | (1) Limit switch, NO contact |
| Limit switch, mechanical | 1 | Limit switch, NC contact, 2 connection points | (1) Limit switch, NC contact |
| Limit switch, mechanical | 1 | Limit switch, change-over contact, 3 connection points | (1) Limit switch, change-over contact |
| Limit switch, mechanical | 4 | Limit switch, double switch, 4 connection points | (1) Limit switch, general, 4 connection points; (2) Limit switch, double NO contact; (3) Limit switch, double NC contact; (4) Limit switch, NO-NC combination |
| Limit switch, mechanical | 1 | Graphic | (1) Graphic |
| Limit switch, mechanical | 1 | Limit switch, variable | (1) Limit switch, variable |
| Light barrier | 1 | Light barrier, NO contact, 2 connection points | (1) Light barrier, NO contact |
| Light barrier | 1 | Light barrier, NC contact, 2 connection points | (1) Light barrier, NC contact |
| Light barrier | 1 | Light barrier, transmitter, 2 connection points | (1) Light barrier, transmitter |
| Light barrier | 4 | Light barrier, 3 connection points | (1) Light barrier, general, 3 connection points; (2) Light barrier, change-over contact; (3) Light barrier, NO contact with power supply; (4) Light barrier, NC contact with power supply |
| Light barrier | 4 | Light barrier, double switch, 4 connection points | (1) Light barrier, general, 4 connection points; (2) Light barrier, double NO contact; (3) Light barrier, double NC contact; (4) Light barrier, NO-NC combination |
| Light barrier | 1 | Graphic | (1) Graphic |
| Light barrier | 1 | Light barrier, variable | (1) Light barrier, variable |
| Proximity switch | 1 | Proximity switch, NO contact, 2 connection points | (1) Proximity switch, NO contact |
| Proximity switch | 1 | Proximity switch, NC contact, 2 connection points | (1) Proximity switch, NC contact |
| Proximity switch | 4 | Proximity switch, 3 connection points | (1) Proximity switch, general, 3 connection points; (2) Proximity switch, change-over contact; (3) Proximity switch, NO contact with power supply; (4) Proximity switch, NC contact with power supply |
| Proximity switch | 4 | Proximity switch, double switch, 4 connection points | (1) Proximity switch, general, 4 connection points; (2) Proximity switch, double NO contact; (3) Proximity switch, double NC contact; (4) Proximity switch, NO-NC combination |
| Proximity switch | 1 | Graphic | (1) Graphic |
| Proximity switch | 1 | Proximity switch, variable | (1) Proximity switch, variable |
| Digital sensor, general | 6 | Digital sensor, NO contact, 2 connection points | (1) Digital sensor, general, NO contact; (2) Digital sensor, NO contact; (3) Digital pressure sensor, NO contact; (4) Digital flow rate sensor, NO contact; (5) Digital level sensor, NO contact; (6) Digital temperature sensor, NO contact |
| Digital sensor, general | 6 | Digital sensor, NC contact, 2 connection points | (1) Digital sensor, general, NC contact; (2) Digital sensor, NC contact; (3) Digital pressure sensor, NC contact; (4) Digital flow rate sensor, NC contact; (5) Digital level sensor, NC contact; (6) Digital temperature sensor, NC contact |
| Digital sensor, general | 8 | Digital sensor, 3 connection points | (1) Digital sensor, general, 3 connection points; (2) Digital sensor, change-over contact; (3) Digital sensor, NO contact with power supply; (4) Digital sensor, NC contact with power supply; (5) Digital pressure sensor, change-over contact; (6) Digital flow rate sensor, change-over contact; (7) Digital level sensor, change-over contact; (8) Digital temperature sensor, change-over contact |
| Digital sensor, general | 4 | Digital sensor, double switch, 4 connection points | (1) Digital sensor, general, 4 connection points; (2) Digital sensor, double NO contact; (3) Digital sensor, double NC contact; (4) Digital sensor, NO-NC combination |
| Digital sensor, general | 1 | Graphic | (1) Graphic |
| Digital sensor, general | 1 | Digital sensor, variable | (1) Digital sensor, variable |
| Analog sensor | 6 | Analog sensor, 2 connection points | (1) Analog sensor, general, 2 connection points; (2) Analog sensor, 2 connection points; (3) Analog pressure sensor, 2 connection points; (4) Analog flow rate sensor, 2 connection points; (5) Analog level sensor, 2 connection points; (6) Analog temperature sensor, 2 connection points |
| Analog sensor | 6 | Analog double sensor, 4 connection points | (1) Analog double sensor, general, 4 connection points; (2) Analog double sensor, 4 connection points; (3) Analog double pressure sensor, 4 connection points; (4) Analog double flow rate sensor, 4 connection points; (5) Analog double level sensor, 4 connection points; (6) Analog double temperature sensor, 4 connection points |
| Analog sensor | 6 | Analog sensor with power supply, 4 connection points | (1) Analog sensor, general, incl. power supply, 4 connection points; (2) Analog temperature sensor incl. power supply, 4 connection points; (3) Analog pressure sensor incl. power supply, 4 connection points; (4) Analog flow rate sensor incl. power supply, 4 conn. points; (5) Analog level sensor incl. power supply, 4 connection points; (6) Analog sensor, with power supply, 4 connection points |
| Analog sensor | 1 | Graphic | (1) Graphic |
| Analog sensor | 1 | Analog sensor, variable | (1) Analog sensor, variable |
| Level detector | 1 | Graphic | (1) Graphic |
| Level detector | 1 | Level detector, variable | (1) Level detector, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Electrical engineering", area "Sensor, switch, and pushbutton", its category and group.
### FDEF-010 Function definitions: Electrical engineering / Voltage source and generator `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Voltage source and generator" of the discipline "Electrical engineering" (6 definitions). Keys derive from the names by lower_snake_case conversion (discipline `electrical_engineering`, area `voltage_source_and_generator`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Voltage source | 1 | Voltage source, 2 connection points | (1) Voltage source, 2 connection points |
| Voltage source | 1 | Graphic | (1) Graphic |
| Voltage source | 1 | Voltage source, variable | (1) Voltage source, variable |
| Generator | 1 | Generator, 2 connection points | (1) Generator, 2 connection points |
| Generator | 1 | Graphic | (1) Graphic |
| Generator | 1 | Generator, variable | (1) Generator, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Electrical engineering", area "Voltage source and generator", its category and group.
### FDEF-011 Function definitions: Electrical engineering / Converter, transformer, and rectifier `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Converter, transformer, and rectifier" of the discipline "Electrical engineering" (23 definitions). Keys derive from the names by lower_snake_case conversion (discipline `electrical_engineering`, area `converter_transformer_and_rectifier`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Transformer | 1 | Transformer, 4 connection points | (1) Transformer, 4 connection points |
| Transformer | 2 | Transformer, 5 connection points | (1) Transformer, 5 connection points with PE; (2) Transformer, 5 connection points without PE |
| Transformer | 1 | Transformer, 6 connection points | (1) Transformer, 6 connection points |
| Transformer | 1 | Transformer, 7 connection points | (1) Transformer, 7 connection points with PE |
| Transformer | 1 | Graphic | (1) Graphic |
| Transformer | 2 | Transformer, variable | (1) Transformer, variable; (2) Transformer with PE, variable |
| Converter | 1 | Current transformer | (1) Current transformer, inductive |
| Converter | 1 | Graphic | (1) Graphic |
| Converter | 11 | Converter, variable | (1) Converter, general, variable; (2) Converter, variable; (3) Measuring transducer, variable; (4) Insulation amplifier, variable; (5) Power supply isolator, variable; (6) Transmitter, temperature, variable; (7) Transmitter, pressure, variable; (8) Transmitter, flow, variable; (9) Transmitter, level, variable; (10) Measuring transducer, current, variable; (11) Measuring transducer, voltage, variable |
| Rectifier | 1 | Graphic | (1) Graphic |
| Rectifier | 1 | Rectifier, variable | (1) Rectifier, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Electrical engineering", area "Converter, transformer, and rectifier", its category and group.
### FDEF-012 Function definitions: Electrical engineering / Signal device, optical and acoustic `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Signal device, optical and acoustic" of the discipline "Electrical engineering" (35 definitions). Keys derive from the names by lower_snake_case conversion (discipline `electrical_engineering`, area `signal_device_optical_and_acoustic`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Signal lamp | 1 | Lamp, single | (1) Lamp, single |
| Signal lamp | 3 | Lamp, 3 connection points | (1) Lamp, general, 3 connection points; (2) Lamp, 3 connection points; (3) LED, 2 colors |
| Signal lamp | 1 | Graphic | (1) Graphic |
| Signal lamp | 1 | Lamp, variable | (1) Lamp, variable |
| Signal device, acoustic | 1 | Signal device, acoustic, single | (1) Signal device, acoustic, single |
| Signal device, acoustic | 3 | Signal device, acoustic, 3 connection points | (1) Signal device, acoustic, general, 3 connection points; (2) Signal device, acoustic, 3 connection points; (3) Signal device, acoustic (2 sounds) |
| Signal device, acoustic | 1 | Graphic | (1) Graphic |
| Signal device, acoustic | 1 | Signal device, acoustic, variable | (1) Signal device, acoustic, variable |
| Measuring instrument | 4 | Measuring instrument, 2 connection points | (1) Measuring instrument, general, 2 connection points; (2) Measuring instrument, 2 connection points; (3) Ammeter; (4) Voltmeter |
| Measuring instrument | 3 | Measuring instrument, 4 connection points | (1) Measuring instrument, general, 4 connection points; (2) Measuring instrument, 4 connection points; (3) AC meter, 4 connection points |
| Measuring instrument | 3 | Measuring instrument, 5 connection points | (1) Measuring instrument, general, 5 connection points; (2) Measuring instrument, 5 connection points; (3) AC meter, 5 connection points |
| Measuring instrument | 1 | Measuring instrument, 8 connection points | (1) Three-phase meter, 8 connection points |
| Measuring instrument | 1 | Measuring instrument, 11 connection points | (1) Three-phase meter, 11 connection points |
| Measuring instrument | 1 | Graphic | (1) Graphic |
| Measuring instrument | 2 | Measuring instrument, variable | (1) Measuring instrument, variable; (2) Counter, variable |
| Data recorder | 1 | Data recorder, 2 connection points | (1) Data recorder, 2 connection points |
| Data recorder | 1 | Graphic | (1) Graphic |
| Data recorder | 1 | Data recorder, variable | (1) Data recorder, variable |
| Display device | 1 | Display device, 2 connection points | (1) Display device, 2 connection points |
| Display device | 1 | Display device, 4 connection points | (1) Display device, 4 connection points |
| Display device | 1 | Display device, 5 connection points | (1) Display device, 5 connection points |
| Display device | 1 | Graphic | (1) Graphic |
| Display device | 1 | Display device, variable | (1) Display device, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Electrical engineering", area "Signal device, optical and acoustic", its category and group.
### FDEF-013 Function definitions: Electrical engineering / Power consumers (motor, heater, light) `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Power consumers (motor, heater, light)" of the discipline "Electrical engineering" (29 definitions). Keys derive from the names by lower_snake_case conversion (discipline `electrical_engineering`, area `power_consumers_motor_heater_light`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Motor | 7 | Motor without PE and winding, 2 connection points | (1) Single-coil motor, general; (2) Single-coil motor without PE; (3) DC motor in protective housing; (4) AC motor in protective housing; (5) Motor winding; (6) Armature; (7) Field |
| Motor | 4 | Motor with PE, 3 connection points | (1) Single-coil motor with PE, general; (2) Simple motor with PE; (3) DC motor with PE; (4) AC motor with PE |
| Motor | 3 | Motor with PE, 4 connection points | (1) Motor with PE, general, 4 connection points; (2) Three-phase motor; (3) AC motor, two directions |
| Motor | 1 | Motor without PE, 4 connection points | (1) Stepper motor |
| Motor | 1 | Graphic | (1) Graphic |
| Motor | 2 | Motor, variable | (1) Motor with PE, variable; (2) Motor, variable |
| Light | 1 | Light, 2 connection points | (1) Light, 2 connection points |
| Light | 1 | Light, 3 connection points | (1) Light, 3 connection points |
| Light | 1 | Graphic | (1) Graphic |
| Light | 2 | Light, variable | (1) Light, variable; (2) Light with PE, variable |
| Heater | 1 | Heater, 2 connection points | (1) Heater, 2 connection points |
| Heater | 1 | Heater, 5 connection points | (1) Heater, 5 connection points |
| Heater | 1 | Heater, 3 connection points | (1) Heater, 3 connection points |
| Heater | 1 | Graphic | (1) Graphic |
| Heater | 2 | Heater, variable | (1) Heater, variable; (2) Heater with PE, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Electrical engineering", area "Power consumers (motor, heater, light)", its category and group.
### FDEF-014 Function definitions: Electrical engineering / Valve, brake, and coupling `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Valve, brake, and coupling" of the discipline "Electrical engineering" (18 definitions). Keys derive from the names by lower_snake_case conversion (discipline `electrical_engineering`, area `valve_brake_and_coupling`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Valve | 1 | Valve, single | (1) Valve, single |
| Valve | 3 | Valve, 3 connection points | (1) Valve, general, 3 connection points; (2) Valve, 3 connection points, without PE; (3) Valve, 3 connection points, with PE |
| Valve | 1 | Graphic | (1) Graphic |
| Valve | 1 | Valve, variable | (1) Valve, variable |
| Brake | 1 | Brake, single | (1) Brake, single |
| Brake | 3 | Brake, 3 connection points | (1) Brake, general, 3 connection points; (2) Brake, 3 connection points, without PE; (3) Brake, 3 connection points, with PE |
| Brake | 1 | Graphic | (1) Graphic |
| Brake | 1 | Brake, variable | (1) Brake, variable |
| Coupling | 1 | Coupling, single | (1) Coupling, single |
| Coupling | 3 | Coupling, 3 connection points | (1) Coupling, general, 3 connection points; (2) Coupling, 3 connection points, without PE; (3) Coupling, 3 connection points, with PE |
| Coupling | 1 | Graphic | (1) Graphic |
| Coupling | 1 | Coupling, variable | (1) Coupling, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Electrical engineering", area "Valve, brake, and coupling", its category and group.
### FDEF-015 Function definitions: Electrical engineering / Electronics and logic item `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Electronics and logic item" of the discipline "Electrical engineering" (61 definitions). Keys derive from the names by lower_snake_case conversion (discipline `electrical_engineering`, area `electronics_and_logic_item`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Capacitor | 1 | Capacitor, single | (1) Capacitor, single |
| Capacitor | 1 | Capacitor, 3 connection points | (1) Capacitor, 3 connection points |
| Capacitor | 1 | Graphic | (1) Graphic |
| Capacitor | 1 | Capacitor, variable | (1) Capacitor, variable |
| Inductivity | 1 | Inductor, single | (1) Inductor, single |
| Inductivity | 1 | Inductor, 3 connection points | (1) Inductor, 3 connection points |
| Inductivity | 1 | Graphic | (1) Graphic |
| Inductivity | 1 | Inductor, variable | (1) Inductor, variable |
| Resistor | 1 | Resistor, single | (1) Resistor, single |
| Resistor | 1 | Resistor, 3 connection points | (1) Resistor, 3 connection points |
| Resistor | 1 | Graphic | (1) Graphic |
| Resistor | 1 | Resistor, variable | (1) Resistor, variable |
| Semiconductor | 1 | Semiconductors, 2 connection points | (1) Semiconductors, 2 connection points |
| Semiconductor | 1 | Semiconductors, 3 connection points | (1) Semiconductors, 3 connection points |
| Semiconductor | 1 | Graphic | (1) Graphic |
| Semiconductor | 1 | Semiconductors, variable | (1) Semiconductors, variable |
| Logic item | 1 | Logic item, 2 connection points | (1) Logic item, 2 connection points |
| Logic item | 1 | Logic item, 3 connection points | (1) Logic item, 3 connection points |
| Logic item | 1 | Logic item, 4 connection points | (1) Logic item, 4 connection points |
| Logic item | 1 | Graphic | (1) Graphic |
| Logic item | 1 | Logic item, variable | (1) Logic item, variable |
| Controller | 1 | Graphic | (1) Graphic |
| Controller | 1 | Controller, variable | (1) Controller, variable |
| Diode | 6 | Diode, 2 connection points | (1) Diode, general, 2 connection points; (2) Zener diode, 2 connection points; (3) Breakdown diode, 2 connection points; (4) Bidirectional diode (DIAC), 2 connection points; (5) Thyristor diode (four-layer diode), 2 connection points; (6) LED, 2 connection points |
| Diode | 2 | Diode, 3 connection points | (1) Thyristor triode (thyristor), general, 3 connection points; (2) Bidirectional thyristor triode (TRIAC), 3 connection points |
| Diode | 1 | Graphic | (1) Graphic |
| Diode | 1 | Diode, variable | (1) Diode, variable |
| Transistor | 1 | Transistor, 2 connection points | (1) Transistor, general, 2 connection points |
| Transistor | 9 | Transistor, 3 connection points | (1) Transistor, general, 3 connection points; (2) Transistor, NPN, 3 connection points; (3) Transistor, PNP, 3 connection points; (4) IGBT transistor, N-channel, 3 connection points; (5) IGBT transistor, P-channel, 3 connection points; (6) Field-effect transistor, N-channel, 3 connection points; (7) Field-effect transistor, P-channel, 3 connection points; (8) Unijunction transistor, N-channel, 3 connection points; (9) Unijunction transistor, P-channel, 3 connection points |
| Transistor | 5 | Transistor, 4 connection points | (1) Transistor, general, 4 connection points; (2) Transistor, PNIN, 4 connection points; (3) Transistor, PNIP, 4 connection points; (4) Field-effect transistor, N-channel, 4 connection points; (5) Field-effect transistor, P-channel, 4 connection points |
| Transistor | 1 | Graphic | (1) Graphic |
| Transistor | 1 | Transistor, variable | (1) Transistor, variable |
| Coupler | 2 | Coupler, 4 connection points | (1) Coupler, general, 4 connection points; (2) Optocoupler, 4 connection points |
| Coupler | 1 | Graphic | (1) Graphic |
| Coupler | 1 | Coupler, variable | (1) Coupler, variable |
| Piezo-electric crystal | 1 | Piezo-electric crystal, 2 connection points | (1) Piezo-electric crystal, general, 2 connection points |
| Piezo-electric crystal | 1 | Piezo-electric crystal, 3 connection points | (1) Piezo-electric crystal, general, 3 connection points |
| Piezo-electric crystal | 1 | Graphic | (1) Graphic |
| Piezo-electric crystal | 1 | Piezo-electric crystal, variable | (1) Piezo-electric crystal, variable |
| Hall generator | 1 | Hall generator, 4 connection points | (1) Hall generator, general, 4 connection points |
| Hall generator | 1 | Graphic | (1) Graphic |
| Hall generator | 1 | Hall generator, variable | (1) Hall generator, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Electrical engineering", area "Electronics and logic item", its category and group.
### FDEF-016 Function definitions: Electrical engineering / Special function in electrical engineering `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Special function in electrical engineering" of the discipline "Electrical engineering" (22 definitions). Keys derive from the names by lower_snake_case conversion (discipline `electrical_engineering`, area `special_function_in_electrical_engineering`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Other | 1 | Graphic | (1) Graphic |
| Other | 2 | Others, variable | (1) Others, variable; (2) Others with PE, variable |
| Device connection point | 5 | Device connection point | (1) Device connection point, general; (2) Device connection point; (3) PE device connection point; (4) N-device connection point; (5) SH device connection point |
| Device connection point | 4 | Device connection point, 2 connection points | (1) Device connection point, 2 connection points; (2) PE device connection point, 2 connection points; (3) N-device connection point, 2 connection points; (4) SH device connection point, 2 connection points |
| Device connection point | 1 | Graphic | (1) Graphic |
| Device connection point | 1 | Device connection point, variable | (1) Device connection point, variable |
| Device box | 2 | Device box | (1) Device box; (2) Field distribution box |
| Busbar | 1 | Busbar connection point | (1) Busbar connection point |
| Busbar | 1 | Busbar connection point, 2 connection points | (1) Busbar connection point, 2 connection points |
| Busbar | 1 | Graphic | (1) Graphic |
| Busbar | 1 | Busbar connection point, variable | (1) Busbar connection point, variable |
| Busbar definition | 1 | Busbar definition | (1) Busbar |
| Phase busbar definition | 1 | Phase busbar definition | (1) Phase busbar |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Electrical engineering", area "Special function in electrical engineering", its category and group.
### FDEF-017 Function definitions: Electrical engineering / Connection splicer / line connector `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Connection splicer / line connector" of the discipline "Electrical engineering" (5 definitions). Keys derive from the names by lower_snake_case conversion (discipline `electrical_engineering`, area `connection_splicer_line_connector`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Connection splicer / line connector | 1 | Line connector, 2 connection points | (1) Line connector |
| Connection splicer / line connector | 1 | Connection splicer, 3 connection points | (1) Connection splicer, 3 connection points |
| Connection splicer / line connector | 1 | Connection splicer, 4 connection points | (1) Connection splicer, 4 connection points |
| Connection splicer / line connector | 1 | Graphic | (1) Graphic |
| Connection splicer / line connector | 1 | Connection splicer, variable | (1) Connection splicer, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Electrical engineering", area "Connection splicer / line connector", its category and group.
### FDEF-018 Function definitions: Fluid power / Pump and pressure intensifier `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Pump and pressure intensifier" of the discipline "Fluid power" (10 definitions). Keys derive from the names by lower_snake_case conversion (discipline `fluid_power`, area `pump_and_pressure_intensifier`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Pump | 1 | Pump, 1 connection point | (1) Pump, 1 connection point |
| Pump | 1 | Pump, 2 connection points | (1) Pump, 2 connection points |
| Pump | 1 | Graphic | (1) Graphic |
| Pump | 1 | Pump, variable | (1) Pump, variable |
| Pressure intensifier | 1 | Pressure intensifier, 1 connection point | (1) Pressure intensifier, 1 connection point |
| Pressure intensifier | 1 | Pressure intensifier, 2 connection points | (1) Pressure intensifier, 2 connection points |
| Pressure intensifier | 1 | Pressure intensifier, 3 connection points | (1) Pressure intensifier, 3 connection points |
| Pressure intensifier | 1 | Pressure intensifier, 4 connection points | (1) Pressure intensifier, 4 connection points |
| Pressure intensifier | 1 | Graphic | (1) Graphic |
| Pressure intensifier | 1 | Pressure intensifier, variable | (1) Pressure intensifier, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Fluid power", area "Pump and pressure intensifier", its category and group.
### FDEF-019 Function definitions: Fluid power / Valve, distributor, and logic item `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Valve, distributor, and logic item" of the discipline "Fluid power" (154 definitions). Keys derive from the names by lower_snake_case conversion (discipline `fluid_power`, area `valve_distributor_and_logic_item`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Directional control valve | 6 | 2/2-way directional control valve | (1) 2/2 directional control valve, general; (2) 2/2-way directional control valve; (3) 2/2 directional control valve, ports 1,2; (4) 2/2 directional control valve, ports 1<>2; (5) 2/2 directional control valve, ports 1>2; (6) 2/2 directional control valve, ports 1<2 |
| Directional control valve | 9 | 3/2-way directional control valve | (1) 3/2 directional control valve, general; (2) 3/2-way directional control valve; (3) 3/2 directional control valve, ports 1,2,3; (4) 3/2 directional control valve, ports 1<>2,3; (5) 3/2 directional control valve, ports 1<>3,2; (6) 3/2 directional control valve, ports 1>2,3; (7) 3/2 directional control valve, ports 1>3,2; (8) 3/2 directional control valve, ports 1<2,3; (9) 3/2 directional control valve, ports 1<3,2 |
| Directional control valve | 9 | 3/3-way directional control valve | (1) 3/3 directional control valve, general; (2) 3/3-way directional control valve; (3) 3/3 directional control valve, ports 1,2,3; (4) 3/3 directional control valve, ports 1<>2,3; (5) 3/3 directional control valve, ports 1<>3,2; (6) 3/3 directional control valve, ports 1>2,3; (7) 3/3 directional control valve, ports 1>3,2; (8) 3/3 directional control valve, ports 1<2,3; (9) 3/3 directional control valve, ports 1<3,2 |
| Directional control valve | 14 | 4/2-way directional control valve | (1) 4/2 directional control valve, general; (2) 4/2-way directional control valve; (3) 4/2 directional control valve, ports 1,2,3,4; (4) 4/2 directional control valve, ports 1<2,3,4; (5) 4/2 directional control valve, ports 1,2,3>4; (6) 4/2 directional control valve, ports 1<>2,3<>4; (7) 4/2 directional control valve, ports 1<>4,2<>3; (8) 4/2 directional control valve, ports 1<2,3>4; (9) 4/2 directional control valve, ports 1>4,2>3; (10) 4/2 directional control valve, 1,3,2-4; (11) 4/2 directional control valve, 1-3,2,4; (12) 4/2 directional control valve, 1-3-4,2; (13) 4/2 directional control valve, 1-2-3,4; (14) 4/2 directional control valve, 1-2-3-4 |
| Directional control valve | 16 | 4/3-way directional control valve | (1) 4/3 directional control valve, general; (2) 4/3-way directional control valve; (3) 4/3 directional control valve, ports 1,2,3,4; (4) 4/3 directional control valve, ports 1<2,3,4; (5) 4/3 directional control valve, ports 1,2,3>4; (6) 4/3 directional control valve, ports 1<>2,3<>4; (7) 4/3 directional control valve, ports 1<>4,2<>3; (8) 4/3 directional control valve, ports 1<2,3>4; (9) 4/3 directional control valve, ports 1>4,2>3; (10) 4/3 directional control valve, 1,3,2-4; (11) 4/3 directional control valve, 1-3,2,4; (12) 4/3 directional control valve, 1-3-4,2; (13) 4/3 directional control valve, 1-2-3,4; (14) 4/3 directional control valve, 1-2-3-4; (15) 4/3 directional control valve, ports 1>4<3, 2; (16) 4/3 directional control valve, ports 1<2>3, 4 |
| Directional control valve | 14 | 4/4-way directional control valve | (1) 4/4 directional control valve, general; (2) 4/4-way directional control valve; (3) 4/4 directional control valve, ports 1,2,3,4; (4) 4/4 directional control valve, ports 1<2,3,4; (5) 4/4 directional control valve, ports 1,2,3>4; (6) 4/4 directional control valve, ports 1<>2,3<>4; (7) 4/4 directional control valve, ports 1<>4,2<>3; (8) 4/4 directional control valve, ports 1<2,3>4; (9) 4/4 directional control valve, ports 1>4,2>3; (10) 4/4 directional control valve, 1,3,2-4; (11) 4/4 directional control valve, 1-3,2,4; (12) 4/4 directional control valve, 1-3-4,2; (13) 4/4 directional control valve, 1-2-3,4; (14) 4/4 directional control valve, 1-2-3-4 |
| Directional control valve | 11 | 5/2-way directional control valve | (1) 5/2 directional control valve, general; (2) 5/2-way directional control valve; (3) 5/2 directional control valve, ports 1,2,3,4,5; (4) 5/2 directional control valve, ports 1<>2,3<>4,5; (5) 5/2 directional control valve, ports 1<>2,3,4<>5; (6) 5/2 directional control valve, ports 1<>3<>4,2,5; (7) 5/2 directional control valve, ports 1>2,3>4,5; (8) 5/2 directional control valve, ports 1>2,3,4>5; (9) 5/2 directional control valve, ports 1>3,2,4<5; (10) 5/2 directional control valve, ports 1<3>4,2,5; (11) 5/2 directional control valve, ports 1<2, 3<>4, 5 |
| Directional control valve | 16 | 5/3-way directional control valve | (1) 5/3 directional control valve, general; (2) 5/3-way directional control valve; (3) 5/3 directional control valve, ports 1,2,3,4,5; (4) 5/3 directional control valve, ports 1<>2,3<>4,5; (5) 5/3 directional control valve, ports 1<>2,3,4<>5; (6) 5/3 directional control valve, ports 1<>3<>4,2,5; (7) 5/3 directional control valve, ports 1>2,3>4,5; (8) 5/3 directional control valve, ports 1>2,3,4>5; (9) 5/3 directional control valve, ports 1>3,2,4<5; (10) 5/3 directional control valve, ports 1<3>4,2,5; (11) 5/3 directional control valve, ports 1>4,2>3,5; (12) 5/3 directional control valve, ports 1<3,2,4>5; (13) 5/3 directional control valve, ports 1, 2, 3<>4, 5; (14) 5/3 directional control valve, ports 1>5<4, 2, 3; (15) 5/3 directional control valve, ports 2>1<3, 1<5, 4; (16) 5/3 directional control valve, ports 1>4, 2, 3, 5 |
| Directional control valve | 10 | 5/4-way directional control valve | (1) 5/4 directional control valve, general; (2) 5/4-way directional control valve; (3) 5/4 directional control valve, ports 1,2,3,4,5; (4) 5/4 directional control valve, ports 1<>2,3<>4,5; (5) 5/4 directional control valve, ports 1<>2,3,4<>5; (6) 5/4 directional control valve, ports 1<>3<>4,2,5; (7) 5/4 directional control valve, ports 1>2,3>4,5; (8) 5/4 directional control valve, ports 1>2,3,4>5; (9) 5/4 directional control valve, ports 1>3,2,4<5; (10) 5/4 directional control valve, ports 1<3>4,2,5 |
| Directional control valve | 1 | Graphic | (1) Graphic |
| Directional control valve | 1 | Directional control valve, variable | (1) Directional control valve, variable |
| Valve | 13 | Valve, 2 connection points | (1) Valve, general, 2 connection points; (2) Valve, 2 connection points; (3) Continuous valve, 2 connection points; (4) Pressure valve, 2 connection points; (5) Isolating valve, 2 connection points; (6) Flow control valve, 2 connection points; (7) One-way flow control valve, 2 connection points; (8) Flow dividing valve, 2 connection points; (9) Thermostat valve, 2 connection points; (10) Throttle valve, 2 connection points; (11) Non-return valve, 2 connection points; (12) Safety valve, 2 connection points; (13) Quick exhaust valve, 2 connection points |
| Valve | 1 | Graphic | (1) Graphic |
| Valve | 13 | Valve, variable | (1) Valve, general, variable; (2) Valve, variable; (3) Continuous valve, variable; (4) Pressure valve, variable; (5) Isolating valve, variable; (6) Flow control valve, variable; (7) One-way flow control valve, variable; (8) Flow dividing valve, variable; (9) Thermostat valve, variable; (10) Throttle valve, variable; (11) Non-return valve, variable; (12) Safety valve, variable; (13) Quick exhaust valve, variable |
| Valve / distributor | 4 | Valve / distributor, 2 connection points | (1) Valve / distributor, general, 2 connection points; (2) Valve / distributor, 2 connection points; (3) Piston distributor, 2 connection points; (4) Progressive feeder, 2 connection points |
| Valve / distributor | 1 | Graphic | (1) Graphic |
| Valve / distributor | 4 | Valve / distributor, variable | (1) Valve / distributor, general, variable; (2) Valve / distributor, variable; (3) Piston distributor, variable; (4) Progressive feeder, variable |
| Operating element | 1 | Operating element, 1 connection point | (1) Operating element, 1 connection point |
| Operating element | 1 | Operating element, 2 connection points | (1) Operating element, 2 connection points |
| Operating element | 1 | Graphic | (1) Graphic |
| Operating element | 1 | Operating element, variable | (1) Operating element, variable |
| Logic item | 1 | Logic item, 2 connection points | (1) Logic item, 2 connection points |
| Logic item | 1 | Logic item, 3 connection points | (1) Logic item, 3 connection points |
| Logic item | 1 | Logic item, 4 connection points | (1) Logic item, 4 connection points |
| Logic item | 1 | Graphic | (1) Graphic |
| Logic item | 1 | Logic item, variable | (1) Logic item, variable |
| Controller | 1 | Graphic | (1) Graphic |
| Controller | 1 | Controller, variable | (1) Controller, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Fluid power", area "Valve, distributor, and logic item", its category and group.
### FDEF-020 Function definitions: Fluid power / Brake and coupling `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Brake and coupling" of the discipline "Fluid power" (8 definitions). Keys derive from the names by lower_snake_case conversion (discipline `fluid_power`, area `brake_and_coupling`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Brake | 1 | Brake, 1 connection point | (1) Brake, 1 connection point |
| Brake | 1 | Brake, 2 connection points | (1) Brake, 2 connection points |
| Brake | 1 | Graphic | (1) Graphic |
| Brake | 1 | Brake, variable | (1) Brake, variable |
| Coupling | 1 | Coupling, 1 connection point | (1) Coupling, 1 connection point |
| Coupling | 1 | Coupling, 2 connection points | (1) Coupling, 2 connection points |
| Coupling | 1 | Graphic | (1) Graphic |
| Coupling | 1 | Coupling, variable | (1) Coupling, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Fluid power", area "Brake and coupling", its category and group.
### FDEF-021 Function definitions: Fluid power / Accumulators and filters `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Accumulators and filters" of the discipline "Fluid power" (15 definitions). Keys derive from the names by lower_snake_case conversion (discipline `fluid_power`, area `accumulators_and_filters`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Accumulator | 1 | Accumulator, 1 connection point | (1) Accumulator, 1 connection point |
| Accumulator | 1 | Accumulator, 2 connection points | (1) Accumulator, 2 connection points |
| Accumulator | 1 | Accumulator, 3 connection points | (1) Accumulator, 3 connection points |
| Accumulator | 1 | Graphic | (1) Graphic |
| Accumulator | 1 | Accumulator, variable | (1) Accumulator, variable |
| Filter | 1 | Filter, 1 connection point | (1) Filter, 1 connection point |
| Filter | 1 | Filter, 2 connection points | (1) Filter, 2 connection points |
| Filter | 1 | Filter, 3 connection points | (1) Filter, 3 connection points |
| Filter | 1 | Graphic | (1) Graphic |
| Filter | 1 | Filter, variable | (1) Filter, variable |
| Separator | 1 | Separator, 1 connection point | (1) Separator, 1 connection point |
| Separator | 1 | Separator, 2 connection points | (1) Separator, 2 connection points |
| Separator | 1 | Separator, 3 connection points | (1) Separator, 3 connection points |
| Separator | 1 | Graphic | (1) Graphic |
| Separator | 1 | Separator, variable | (1) Separator, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Fluid power", area "Accumulators and filters", its category and group.
### FDEF-022 Function definitions: Fluid power / Actuators, heater, heat exchanger `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Actuators, heater, heat exchanger" of the discipline "Fluid power" (28 definitions). Keys derive from the names by lower_snake_case conversion (discipline `fluid_power`, area `actuators_heater_heat_exchanger`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Cylinder | 1 | Cylinder, 1 connection point | (1) Cylinder, 1 connection point |
| Cylinder | 1 | Cylinder, 2 connection points | (1) Cylinder, 2 connection points |
| Cylinder | 1 | Cylinder, 3 connection points | (1) Cylinder, 3 connection points |
| Cylinder | 1 | Cylinder, 4 connection points | (1) Cylinder, 4 connection points |
| Cylinder | 1 | Graphic | (1) Graphic |
| Cylinder | 1 | Cylinder, variable | (1) Cylinder, variable |
| Fluid motor | 1 | Motor, 1 connection point | (1) Motor, 1 connection point |
| Fluid motor | 1 | Motor, 2 connection points | (1) Motor, 2 connection points |
| Fluid motor | 1 | Motor, 3 connection points | (1) Motor, 3 connection points |
| Fluid motor | 1 | Graphic | (1) Graphic |
| Fluid motor | 1 | Motor, variable | (1) Motor, variable |
| Heater | 1 | Heater, 1 connection point | (1) Heater, 1 connection point |
| Heater | 1 | Heater, 2 connection points | (1) Heater, 2 connection points |
| Heater | 1 | Heater, 3 connection points | (1) Heater, 3 connection points |
| Heater | 1 | Graphic | (1) Graphic |
| Heater | 1 | Heater, variable | (1) Heater, variable |
| Heat exchanger | 1 | Heat exchanger, 1 connection point | (1) Heat exchanger, 1 connection point |
| Heat exchanger | 1 | Heat exchanger, 2 connection points | (1) Heat exchanger, 2 connection points |
| Heat exchanger | 1 | Heat exchanger, 3 connection points | (1) Heat exchanger, 3 connection points |
| Heat exchanger | 1 | Graphic | (1) Graphic |
| Heat exchanger | 1 | Heat exchanger, variable | (1) Heat exchanger, variable |
| Actuators, general | 3 | Actuator, general, 1 connection point | (1) Actuator, general, 1 connection point; (2) Actuator, 1 connection point; (3) Suction cup, 1 connection point |
| Actuators, general | 1 | Actuator, general, 2 connection points | (1) Actuator, 2 connection points |
| Actuators, general | 1 | Actuator, general, 3 connection points | (1) Actuator, 3 connection points |
| Actuators, general | 1 | Graphic | (1) Graphic |
| Actuators, general | 1 | Actuator, general, variable | (1) Actuator, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Fluid power", area "Actuators, heater, heat exchanger", its category and group.
### FDEF-023 Function definitions: Fluid power / Signal device, optical and acoustic `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Signal device, optical and acoustic" of the discipline "Fluid power" (20 definitions). Keys derive from the names by lower_snake_case conversion (discipline `fluid_power`, area `signal_device_optical_and_acoustic`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Signal device, optical | 1 | Signal device, optical, 1 connection point | (1) Signal device, optical, 1 connection point |
| Signal device, optical | 1 | Signal device, optical, 2 connection points | (1) Signal device, optical, 2 connection points |
| Signal device, optical | 1 | Graphic | (1) Graphic |
| Signal device, optical | 1 | Signal device, optical, variable | (1) Signal device, optical, variable |
| Signal device, acoustic | 3 | Signal device, acoustic, 1 connection point | (1) Signal device, acoustic, general, 1 connection point; (2) Signal device, acoustic, 1 connection point; (3) Horn, 1 connection point |
| Signal device, acoustic | 3 | Signal device, acoustic, 2 connection points | (1) Signal device, acoustic, general, 2 connection points; (2) Signal device, acoustic, 2 connection points; (3) Horn, 2 connection points |
| Signal device, acoustic | 1 | Graphic | (1) Graphic |
| Signal device, acoustic | 1 | Signal device, acoustic, variable | (1) Signal device, acoustic, variable |
| Measuring instrument | 1 | Measuring instrument, 1 connection point | (1) Measuring instrument, 1 connection point |
| Measuring instrument | 1 | Measuring instrument, 2 connection points | (1) Measuring instrument, 2 connection points |
| Measuring instrument | 1 | Graphic | (1) Graphic |
| Measuring instrument | 1 | Measuring instrument, variable | (1) Measuring instrument, variable |
| Data recorder | 1 | Data recorder, 1 connection point | (1) Data recorder, 1 connection point |
| Data recorder | 1 | Data recorder, 2 connection points | (1) Data recorder, 2 connection points |
| Data recorder | 1 | Graphic | (1) Graphic |
| Data recorder | 1 | Data recorder, variable | (1) Data recorder, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Fluid power", area "Signal device, optical and acoustic", its category and group.
### FDEF-024 Function definitions: Fluid power / Conduit / line `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Conduit / line" of the discipline "Fluid power" (3 definitions). Keys derive from the names by lower_snake_case conversion (discipline `fluid_power`, area `conduit_line`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Conduit / line | 3 | Conduit / line | (1) Conduit definition; (2) Hose line definition; (3) Piping definition |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Fluid power", area "Conduit / line", its category and group.
### FDEF-025 Function definitions: Fluid power / Connection splicer / line connector, accessories `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Connection splicer / line connector, accessories" of the discipline "Fluid power" (18 definitions). Keys derive from the names by lower_snake_case conversion (discipline `fluid_power`, area `connection_splicer_line_connector_accessories`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Connection splicer / line connector | 3 | Line connector, 2 connection points | (1) Line connector; (2) Reducer; (3) Compensator |
| Connection splicer / line connector | 1 | Connection splicer, 3 connection points | (1) Connection splicer, 3 connection points |
| Connection splicer / line connector | 1 | Connection splicer, 4 connection points | (1) Connection splicer, 4 connection points |
| Connection splicer / line connector | 1 | Graphic | (1) Graphic |
| Connection splicer / line connector | 1 | Connection splicer, variable | (1) Connection splicer, variable |
| Accessories | 4 | Accessories, 1 connection point | (1) Accessories, general, 1 connection point; (2) Accessories, 1 connection point; (3) Silencer; (4) Lock, plug |
| Accessories | 1 | Graphic | (1) Graphic |
| Accessories | 1 | Accessories, variable | (1) Accessories, variable |
| Plug-in connector | 4 | Plug-in connector, 2 connection points | (1) Plug-in connector, general; (2) Male and female pin; (3) Male pin, 2 connection points; (4) Female pin, 2 connection points |
| Control valve /screw connection | 1 | Control valve / screw connection, 2 connection points | (1) Control valve / screw connection, 2 connection points |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Fluid power", area "Connection splicer / line connector, accessories", its category and group.
### FDEF-026 Function definitions: Fluid power / Special function `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Special function" of the discipline "Fluid power" (7 definitions). Keys derive from the names by lower_snake_case conversion (discipline `fluid_power`, area `special_function`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Other (fluid) | 1 | Graphic | (1) Graphic |
| Other (fluid) | 1 | Others (fluid), variable | (1) Others (fluid), variable |
| Device connection point (fluid) | 1 | Device connection point (fluid) | (1) Device connection point (fluid) |
| Device connection point (fluid) | 1 | Device connection point (fluid), 2 connection points | (1) Device connection point (fluid), 2 connection points |
| Device connection point (fluid) | 1 | Graphic | (1) Graphic |
| Device connection point (fluid) | 1 | Device connection point (fluid), variable | (1) Device connection point (fluid), variable |
| Device box (fluid) | 1 | Device box (fluid) | (1) Device box (fluid) |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Fluid power", area "Special function", its category and group.
### FDEF-027 Function definitions: Fluid power / Sensors `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Sensors" of the discipline "Fluid power" (12 definitions). Keys derive from the names by lower_snake_case conversion (discipline `fluid_power`, area `sensors`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Sensor | 5 | Sensor, 1 fluid connection point | (1) Sensor, general; (2) Pressure sensor; (3) Flow rate sensor; (4) Level sensor; (5) Temperature sensor |
| Sensor | 5 | Sensor, 2 fluid connection points | (1) Sensor, general; (2) Pressure sensor; (3) Flow rate sensor; (4) Level sensor; (5) Temperature sensor |
| Sensor | 1 | Graphic | (1) Graphic |
| Sensor | 1 | Sensor, variable | (1) Sensor, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Fluid power", area "Sensors", its category and group.
### FDEF-028 Function definitions: Fluid power / PLC / Bus (fluid) `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "PLC / Bus (fluid)" of the discipline "Fluid power" (36 definitions). Keys derive from the names by lower_snake_case conversion (discipline `fluid_power`, area `plc_bus_fluid`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| PLC connection point (fluid) | 6 | PLC connection point (fluid), I / O, 1 connection point | (1) PLC connection point (fluid), general; (2) PLC connection point (fluid), DI; (3) PLC connection point (fluid), DO; (4) PLC connection point (fluid), AI; (5) PLC connection point (fluid), AO; (6) PLC connection point (fluid), multifunction |
| PLC connection point (fluid) | 8 | PLC connection point (fluid), card power supply, 1 conn. point | (1) PLC connection point (fluid), PLC CPS (undefined); (2) PLC connection point (fluid), PLC CPS (L); (3) PLC connection point (fluid), PLC CPS (N); (4) PLC connection point (fluid), PLC CPS (PE); (5) PLC connection point (fluid), PLC CPS (+); (6) PLC connection point (fluid), PLC CPS (M); (7) PLC connection point (fluid), PLC CPS (-); (8) PLC connection point (fluid), PLC CPS (SH) |
| PLC connection point (fluid) | 8 | PLC connection point (fluid), power supply, 1 connection point | (1) PLC connection point (fluid), PLC PS (undefined); (2) PLC connection point (fluid), PLC PS (L); (3) PLC connection point (fluid), PLC PS (N); (4) PLC connection point (fluid), PLC PS (PE); (5) PLC connection point (fluid), PLC PS (+); (6) PLC connection point (fluid), PLC PS (M); (7) PLC connection point (fluid), PLC PS (-); (8) PLC connection point (fluid), PLC PS (SH) |
| PLC connection point (fluid) | 2 | PLC connection point (fluid), network / bus cable | (1) Network / bus cable connection point (fluid), general; (2) Network / bus cable connection point (fluid), switch connection point |
| PLC connection point (fluid) | 2 | PLC connection point (fluid), network / bus cable, 2 conn. points | (1) Network / bus cable connection point (fluid), general; (2) Network / bus cable connection point (fluid), throughput |
| PLC connection point (fluid) | 1 | PLC connection point (fluid), 2 connection points | (1) PLC connection point (fluid), general, 2 connection points |
| PLC connection point (fluid) | 1 | PLC connection point (fluid), internal | (1) PLC connection point (fluid), internal, general |
| PLC connection point (fluid) | 1 | Graphic | (1) Graphic |
| PLC connection point (fluid) | 6 | PLC connection point (fluid), variable | (1) PLC connection point (fluid), general, variable; (2) PLC connection point (fluid), variable; (3) PLC connection point (fluid), variable, DI; (4) PLC connection point (fluid), variable, DO; (5) PLC connection point (fluid), variable, AI; (6) PLC connection point (fluid), variable, AO |
| PLC box (fluid) | 1 | PLC box (fluid) | (1) PLC box (fluid) |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Fluid power", area "PLC / Bus (fluid)", its category and group.
### FDEF-029 Function definitions: Process engineering / Container `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Container" of the discipline "Process engineering" (10 definitions). Keys derive from the names by lower_snake_case conversion (discipline `process_engineering`, area `container`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Container | 6 | Container | (1) Container; (2) Tank; (3) Bunker; (4) Silo; (5) Column; (6) Reactor |
| Container connection point | 1 | Container connection point | (1) Container connection point |
| Container connection point | 1 | Container connection point, 2 connection points | (1) Container connection point, 2 connection points |
| Container connection point | 1 | Graphic | (1) Graphic |
| Container connection point | 1 | Container connection point, variable | (1) Container connection point, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Process engineering", area "Container", its category and group.
### FDEF-030 Function definitions: Process engineering / Heating, cooling, drying `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Heating, cooling, drying" of the discipline "Process engineering" (29 definitions). Keys derive from the names by lower_snake_case conversion (discipline `process_engineering`, area `heating_cooling_drying`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Container sheath | 1 | Container sheath, 2 connection points | (1) Container sheath, 2 connection points |
| Container sheath | 1 | Graphic | (1) Graphic |
| Container sheath | 1 | Container sheath, variable | (1) Container sheath, variable |
| Container pipe coil | 1 | Container pipe coil, 2 connection points | (1) Container pipe coil, 2 connection points |
| Container pipe coil | 1 | Graphic | (1) Graphic |
| Container pipe coil | 1 | Container pipe coil, variable | (1) Container pipe coil, variable |
| Heat exchanger | 1 | Heat exchanger, 4 connection points | (1) Heat exchanger, 4 connection points |
| Heat exchanger | 1 | Graphic | (1) Graphic |
| Heat exchanger | 1 | Heat exchanger, variable | (1) Heat exchanger, variable |
| Cooler | 3 | Cooler, 2 connection points | (1) Cooler, general, 2 connection points; (2) Cooler, 2 connection points; (3) Cooling tower, 2 connection points |
| Cooler | 1 | Cooler, 4 connection points | (1) Cooler, 4 connection points |
| Cooler | 1 | Graphic | (1) Graphic |
| Cooler | 1 | Cooler, variable | (1) Cooler, variable |
| Steam boiler | 1 | Steam boiler, 2 connection points | (1) Steam boiler, 2 connection points |
| Steam boiler | 1 | Graphic | (1) Graphic |
| Steam boiler | 1 | Steam boiler, variable | (1) Steam boiler, variable |
| Evaporator | 1 | Evaporator, 5 connection points | (1) Evaporator, 5 connection points |
| Evaporator | 1 | Graphic | (1) Graphic |
| Evaporator | 1 | Evaporator, variable | (1) Evaporator, variable |
| Furnace | 1 | Furnace, 2 connection points | (1) Furnace, 2 connection points |
| Furnace | 1 | Furnace, 4 connection points | (1) Furnace, 4 connection points |
| Furnace | 1 | Graphic | (1) Graphic |
| Furnace | 1 | Furnace, variable | (1) Furnace, variable |
| Dryer | 1 | Dryer, 3 connection points | (1) Dryer, 3 connection points |
| Dryer | 1 | Dryer, 4 connection points | (1) Dryer, 4 connection points |
| Dryer | 1 | Graphic | (1) Graphic |
| Dryer | 1 | Dryer, variable | (1) Dryer, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Process engineering", area "Heating, cooling, drying", its category and group.
### FDEF-031 Function definitions: Process engineering / Filter, separator, strainer `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Filter, separator, strainer" of the discipline "Process engineering" (10 definitions). Keys derive from the names by lower_snake_case conversion (discipline `process_engineering`, area `filter_separator_strainer`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Filter | 1 | Filter, 2 connection points | (1) Filter, 2 connection points |
| Filter | 1 | Filter, 3 connection points | (1) Filter, 3 connection points |
| Filter | 1 | Graphic | (1) Graphic |
| Filter | 1 | Filter, variable | (1) Filter, variable |
| Separator | 1 | Separator, 3 connection points | (1) Separator, 3 connection points |
| Separator | 1 | Graphic | (1) Graphic |
| Separator | 1 | Separator, variable | (1) Separator, variable |
| Strainer | 1 | Strainer, 3 connection points | (1) Strainer, 3 connection points |
| Strainer | 1 | Graphic | (1) Graphic |
| Strainer | 1 | Strainer, variable | (1) Strainer, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Process engineering", area "Filter, separator, strainer", its category and group.
### FDEF-032 Function definitions: Process engineering / Mixer, stirrer, kneader `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Mixer, stirrer, kneader" of the discipline "Process engineering" (9 definitions). Keys derive from the names by lower_snake_case conversion (discipline `process_engineering`, area `mixer_stirrer_kneader`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Mixer | 1 | Mixer, 3 connection points | (1) Mixer, 3 connection points |
| Mixer | 1 | Graphic | (1) Graphic |
| Mixer | 1 | Mixer, variable | (1) Mixer, variable |
| Stirrer | 1 | Stirrer, 3 connection points | (1) Stirrer, 3 connection points |
| Stirrer | 1 | Graphic | (1) Graphic |
| Stirrer | 1 | Stirrer, variable | (1) Stirrer, variable |
| Kneader | 1 | Kneader, 3 connection points | (1) Kneader, 3 connection points |
| Kneader | 1 | Graphic | (1) Graphic |
| Kneader | 1 | Kneader, variable | (1) Kneader, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Process engineering", area "Mixer, stirrer, kneader", its category and group.
### FDEF-033 Function definitions: Process engineering / Pump, air compressor, compressor `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Pump, air compressor, compressor" of the discipline "Process engineering" (20 definitions). Keys derive from the names by lower_snake_case conversion (discipline `process_engineering`, area `pump_air_compressor_compressor`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Pump | 1 | Pump, 2 connection points | (1) Pump, 2 connection points |
| Pump | 1 | Pump, 3 connection points | (1) Pump, 3 connection points |
| Pump | 1 | Graphic | (1) Graphic |
| Pump | 1 | Pump, variable | (1) Pump, variable |
| Air compressor | 1 | Air compressor, 2 connection points | (1) Air compressor, 2 connection points |
| Air compressor | 1 | Air compressor, 3 connection points | (1) Air compressor, 3 connection points |
| Air compressor | 1 | Graphic | (1) Graphic |
| Air compressor | 1 | Air compressor, variable | (1) Air compressor, variable |
| Compressor | 1 | Compressor, 2 connection points | (1) Compressor, 2 connection points |
| Compressor | 1 | Compressor, 3 connection points | (1) Compressor, 3 connection points |
| Compressor | 1 | Graphic | (1) Graphic |
| Compressor | 1 | Compressor, variable | (1) Compressor, variable |
| Vacuum pump | 1 | Vacuum pump, 2 connection points | (1) Vacuum pump, 2 connection points |
| Vacuum pump | 1 | Vacuum pump, 3 connection points | (1) Vacuum pump, 3 connection points |
| Vacuum pump | 1 | Graphic | (1) Graphic |
| Vacuum pump | 1 | Vacuum pump, variable | (1) Vacuum pump, variable |
| Ventilator | 1 | Ventilator, 2 connection points | (1) Ventilator, 2 connection points |
| Ventilator | 1 | Ventilator, 3 connection points | (1) Ventilator, 3 connection points |
| Ventilator | 1 | Graphic | (1) Graphic |
| Ventilator | 1 | Ventilator, variable | (1) Ventilator, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Process engineering", area "Pump, air compressor, compressor", its category and group.
### FDEF-034 Function definitions: Process engineering / Lifter, conveyor, transporter `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Lifter, conveyor, transporter" of the discipline "Process engineering" (12 definitions). Keys derive from the names by lower_snake_case conversion (discipline `process_engineering`, area `lifter_conveyor_transporter`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Lifter | 1 | Lifter, 2 connection points | (1) Lifter, 2 connection points |
| Lifter | 1 | Lifter, 3 connection points | (1) Lifter, 3 connection points |
| Lifter | 1 | Graphic | (1) Graphic |
| Lifter | 1 | Lifter, variable | (1) Lifter, variable |
| Conveyor | 1 | Conveyor, 2 connection points | (1) Conveyor, 2 connection points |
| Conveyor | 1 | Conveyor, 3 connection points | (1) Conveyor, 3 connection points |
| Conveyor | 1 | Graphic | (1) Graphic |
| Conveyor | 1 | Conveyor, variable | (1) Conveyor, variable |
| Transporter | 1 | Transporter, 2 connection points | (1) Transporter, 2 connection points |
| Transporter | 1 | Transporter, 3 connection points | (1) Transporter, 3 connection points |
| Transporter | 1 | Graphic | (1) Graphic |
| Transporter | 1 | Transporter, variable | (1) Transporter, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Process engineering", area "Lifter, conveyor, transporter", its category and group.
### FDEF-035 Function definitions: Process engineering / Scale, measurement system `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Scale, measurement system" of the discipline "Process engineering" (8 definitions). Keys derive from the names by lower_snake_case conversion (discipline `process_engineering`, area `scale_measurement_system`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Scale | 1 | Scale, 2 connection points | (1) Scale, 2 connection points |
| Scale | 1 | Scale, 3 connection points | (1) Scale, 3 connection points |
| Scale | 1 | Graphic | (1) Graphic |
| Scale | 1 | Scale, variable | (1) Scale, variable |
| Measurement system | 1 | Measurement system, 2 connection points | (1) Measurement system, 2 connection points |
| Measurement system | 1 | Measurement system, 3 connection points | (1) Measurement system, 3 connection points |
| Measurement system | 1 | Graphic | (1) Graphic |
| Measurement system | 1 | Measurement system, variable | (1) Measurement system, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Process engineering", area "Scale, measurement system", its category and group.
### FDEF-036 Function definitions: Process engineering / Engine `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Engine" of the discipline "Process engineering" (3 definitions). Keys derive from the names by lower_snake_case conversion (discipline `process_engineering`, area `engine`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Engine | 1 | Engine, 1 connection point | (1) Engine, 1 connection point |
| Engine | 1 | Graphic | (1) Graphic |
| Engine | 1 | Engine, variable | (1) Engine, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Process engineering", area "Engine", its category and group.
### FDEF-037 Function definitions: Process engineering / Valves `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Valves" of the discipline "Process engineering" (40 definitions). Keys derive from the names by lower_snake_case conversion (discipline `process_engineering`, area `valves`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Shut-off control valve | 5 | Shut-off control valve, 2 connection points | (1) Shut-off control valve, general, 2 connection points; (2) Shut-off control valve, 2 connection points; (3) Shut-off valve, 2 connection points; (4) Shut-off flap, 2 connection points; (5) Shut-off cock, 2 connection points |
| Shut-off control valve | 1 | Graphic | (1) Graphic |
| Shut-off control valve | 1 | Shut-off control valve, variable | (1) Shut-off control valve, variable |
| Three-way valve | 5 | Three-way valve, 3 connection points | (1) Three-way valve, general, 3 connection points; (2) Three-way valve, 3 connection points; (3) Three-port valve, 3 connection points; (4) Three-way flap, 3 connection points; (5) Three-way cock, 3 connection points |
| Three-way valve | 1 | Graphic | (1) Graphic |
| Three-way valve | 1 | Three-way valve, variable | (1) Three-way valve, variable |
| Check control valve | 4 | Check control valve, 2 connection points | (1) Check control valve, general, 2 connection points; (2) Check control valve, 2 connection points; (3) Non-return valve, 2 connection points; (4) Check flap, 2 connection points |
| Check control valve | 1 | Graphic | (1) Graphic |
| Check control valve | 1 | Check control valve, variable | (1) Check control valve, variable |
| Safety control valve | 5 | Safety fitting, 2 connection points | (1) Safety fitting, general, 2 connection points; (2) Safety fitting, 2 connection points; (3) Safety valve, 2 connection points; (4) Safety flap, 2 connection points; (5) Safety cock, 2 connection points |
| Safety control valve | 1 | Graphic | (1) Graphic |
| Safety control valve | 1 | Safety fitting, variable | (1) Safety fitting, variable |
| Control fitting | 4 | Control fitting, 2 connection points | (1) Control fitting, general, 2 connection points; (2) Control fitting, 2 connection points; (3) Control valve, 2 connection points; (4) Control flap, 2 connection points |
| Control fitting | 1 | Graphic | (1) Graphic |
| Control fitting | 1 | Control fitting, variable | (1) Control fitting, variable |
| Four-way fitting | 5 | Four-way fitting, 4 connection points | (1) Four-way fitting, general, 4 connection points; (2) Four-way fitting, 4 connection points; (3) Four-way valve, 4 connection points; (4) Four-way flap, 4 connection points; (5) Four-way cock, 4 connection points |
| Four-way fitting | 1 | Graphic | (1) Graphic |
| Four-way fitting | 1 | Four-way fitting, variable | (1) Four-way fitting, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Process engineering", area "Valves", its category and group.
### FDEF-038 Function definitions: Process engineering / Pipeline part `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Pipeline part" of the discipline "Process engineering" (20 definitions). Keys derive from the names by lower_snake_case conversion (discipline `process_engineering`, area `pipeline_part`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Pipeline parts | 7 | Pipeline part, 1 connection point | (1) Piping part, general, 1 connection point; (2) Pipeline part, 1 connection point; (3) Throttle plate, 1 connection point; (4) Dummy plate, 1 connection point; (5) Funnel, 1 connection point; (6) Outlet, 1 connection point; (7) Silencer, 1 connection point |
| Pipeline parts | 11 | Pipeline part, 2 connection points | (1) Piping part, general, 2 connection points; (2) Pipeline part, 2 connection points; (3) Sight glass, 2 connection points; (4) Silencer, 2 connection points; (5) Mixing nozzle, 2 connection points; (6) Dirt trap, 2 connection points; (7) Condensate drain, 2 connection points; (8) Flange pair, 2 connection points; (9) Reducer, 2 connection points; (10) Coupling, 2 connection points; (11) Siphon, 2 connection points |
| Pipeline parts | 1 | Graphic | (1) Graphic |
| Pipeline parts | 1 | Pipeline part, variable | (1) Pipeline part, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Process engineering", area "Pipeline part", its category and group.
### FDEF-039 Function definitions: Process engineering / Crusher, sifter, sorter, metering hopper `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Crusher, sifter, sorter, metering hopper" of the discipline "Process engineering" (24 definitions). Keys derive from the names by lower_snake_case conversion (discipline `process_engineering`, area `crusher_sifter_sorter_metering_hopper`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Crusher | 1 | Crusher, 2 connection points | (1) Crusher, 2 connection points |
| Crusher | 1 | Crusher, 3 connection points | (1) Crusher, 3 connection points |
| Crusher | 1 | Graphic | (1) Graphic |
| Crusher | 1 | Crusher, variable | (1) Crusher, variable |
| Former | 3 | Former, 2 connection points | (1) Former, general, 2 connection points; (2) Former, 2 connection points; (3) Press, 2 connection points |
| Former | 3 | Former, 3 connection points | (1) Former, general, 3 connection points; (2) Former, 3 connection points; (3) Press, 3 connection points |
| Former | 1 | Graphic | (1) Graphic |
| Former | 1 | Former, variable | (1) Former, variable |
| Metering hopper | 1 | Metering hopper, 2 connection points | (1) Metering hopper, 2 connection points |
| Metering hopper | 1 | Metering hopper, 3 connection points | (1) Metering hopper, 3 connection points |
| Metering hopper | 1 | Graphic | (1) Graphic |
| Metering hopper | 1 | Metering hopper, variable | (1) Metering hopper, variable |
| Sifter | 1 | Sifter, 2 connection points | (1) Sifter, 2 connection points |
| Sifter | 1 | Sifter, 3 connection points | (1) Sifter, 3 connection points |
| Sifter | 1 | Graphic | (1) Graphic |
| Sifter | 1 | Sifter, variable | (1) Sifter, variable |
| Sorter | 1 | Sorter, 2 connection points | (1) Sorter, 2 connection points |
| Sorter | 1 | Sorter, 3 connection points | (1) Sorter, 3 connection points |
| Sorter | 1 | Graphic | (1) Graphic |
| Sorter | 1 | Sorter, variable | (1) Sorter, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Process engineering", area "Crusher, sifter, sorter, metering hopper", its category and group.
### FDEF-040 Function definitions: Process engineering / Centrifuge `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Centrifuge" of the discipline "Process engineering" (4 definitions). Keys derive from the names by lower_snake_case conversion (discipline `process_engineering`, area `centrifuge`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Centrifuge | 1 | Centrifuge, 2 connection points | (1) Centrifuge, 2 connection points |
| Centrifuge | 1 | Centrifuge, 3 connection points | (1) Centrifuge, 3 connection points |
| Centrifuge | 1 | Graphic | (1) Graphic |
| Centrifuge | 1 | Centrifuge, variable | (1) Centrifuge, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Process engineering", area "Centrifuge", its category and group.
### FDEF-041 Function definitions: Process engineering / Other part sections `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Other part sections" of the discipline "Process engineering" (23 definitions). Keys derive from the names by lower_snake_case conversion (discipline `process_engineering`, area `other_part_sections`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Suspension | 1 | Suspension, 1 connection point | (1) Suspension, 1 connection point |
| Suspension | 1 | Suspension, 2 connection points | (1) Suspension, 2 connection points |
| Suspension | 1 | Graphic | (1) Graphic |
| Suspension | 1 | Suspension, variable | (1) Suspension, variable |
| Chimney | 1 | Chimney, 1 connection point | (1) Chimney, 1 connection point |
| Chimney | 1 | Chimney, 2 connection points | (1) Chimney, 2 connection points |
| Chimney | 1 | Graphic | (1) Graphic |
| Chimney | 1 | Chimney, variable | (1) Chimney, variable |
| Electrolysis cell | 1 | Electrolysis cell, 2 connection points | (1) Electrolysis cell, 2 connection points |
| Electrolysis cell | 1 | Electrolysis cell, 3 connection points | (1) Electrolysis cell, 3 connection points |
| Electrolysis cell | 1 | Graphic | (1) Graphic |
| Electrolysis cell | 1 | Electrolysis cell, variable | (1) Electrolysis cell, variable |
| Extraction hood | 1 | Extraction hood, 1 connection point | (1) Extraction hood, 1 connection point |
| Extraction hood | 1 | Extraction hood, 2 connection points | (1) Extraction hood, 2 connection points |
| Extraction hood | 1 | Graphic | (1) Graphic |
| Extraction hood | 1 | Extraction hood, variable | (1) Extraction hood, variable |
| Other | 1 | Graphic | (1) Graphic |
| Other | 1 | Other (process engineering), variable | (1) Other (process engineering), variable |
| Device connection point (process engineering) | 1 | Device connection point (process engineering) | (1) Device connection point (process engineering) |
| Device connection point (process engineering) | 1 | Device connection point (process engineering), 2 connection points | (1) Device connection point (process engineering), 2 connection points |
| Device connection point (process engineering) | 1 | Graphic | (1) Graphic |
| Device connection point (process engineering) | 1 | Device connection point (process engineering), variable | (1) Device connection point (process engineering), variable |
| Device box (process engineering) | 1 | Device box (process engineering) | (1) Device box (process engineering) |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Process engineering", area "Other part sections", its category and group.
### FDEF-042 Function definitions: Process engineering / Connection splicer / line connector, accessories `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Connection splicer / line connector, accessories" of the discipline "Process engineering" (11 definitions). Keys derive from the names by lower_snake_case conversion (discipline `process_engineering`, area `connection_splicer_line_connector_accessories`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Connection splicer / line connector | 4 | Line connector, 2 connection points | (1) Line connector, general; (2) Line connector; (3) Reducer; (4) Compensator |
| Connection splicer / line connector | 1 | Connection splicer, 3 connection points | (1) Connection splicer, 3 connection points |
| Connection splicer / line connector | 1 | Connection splicer, 4 connection points | (1) Connection splicer, 4 connection points |
| Connection splicer / line connector | 1 | Graphic | (1) Graphic |
| Connection splicer / line connector | 1 | Connection splicer, variable | (1) Connection splicer, variable |
| Accessories | 1 | Accessories, 1 connection point | (1) Accessories |
| Accessories | 1 | Graphic | (1) Graphic |
| Accessories | 1 | Accessories, variable | (1) Accessories, variable |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Process engineering", area "Connection splicer / line connector, accessories", its category and group.
### FDEF-043 Function definitions: Mechanics / Enclosure system `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Enclosure system" of the discipline "Mechanics" (4 definitions). Keys derive from the names by lower_snake_case conversion (discipline `mechanics`, area `enclosure_system`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Enclosure | 1 | Enclosure | (1) Enclosure |
| Enclosure | 1 | Body | (1) Body |
| Enclosure | 1 | Frame profile | (1) Frame profile |
| Enclosure | 1 | Profile | (1) Profile |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Mechanics", area "Enclosure system", its category and group.
### FDEF-044 Function definitions: Mechanics / System accessories `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "System accessories" of the discipline "Mechanics" (37 definitions). Keys derive from the names by lower_snake_case conversion (discipline `mechanics`, area `system_accessories`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Housings | 2 | Floor | (1) Floor sheet; (2) Flange plate |
| Housings | 3 | Top cover | (1) Top module; (2) Side panel for top module; (3) Roof component |
| Housings | 1 | Mounting panel | (1) Mounting panel |
| Housings | 4 | Panel | (1) Cover; (2) Module panel; (3) Partition; (4) Panel |
| Housings | 5 | Base | (1) Cable patching space; (2) Cable patching space, side panel; (3) Base; (4) Socket orifice; (5) Base element |
| Housings | 1 | Door | (1) Door |
| Housings | 1 | Cover | (1) Cover |
| Routing path | 1 | Wire duct | (1) Wire duct |
| Housing accessories for internal extension | 1 | Chassis | (1) Chassis |
| Housing accessories for internal extension | 3 | Rail | (1) Rail; (2) Mounting rail; (3) Profile rail |
| Lock system | 4 | Lock system | (1) Lock system; (2) Handle; (3) Hinge; (4) Lock usage |
| System accessories | 4 | General | (1) Enclosure component; (2) Transport lug; (3) Cable gland; (4) Adjoining accessories |
| 19'' design | 2 | Pivoting frame | (1) Pivoting frame; (2) Pivoting frame, mounting set |
| 19'' design | 1 | Profile | (1) Profile, 19 inch |
| 19'' design | 1 | Front frame | (1) Front frame |
| Routing accessories | 1 | Cable / hose fastening | (1) Cable / hose fastening |
| Routing accessories | 1 | Cable / hose tie | (1) Cable / hose tie |
| Routing accessories | 1 | Cable / hose protection | (1) Cable / hose protection |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Mechanics", area "System accessories", its category and group.
### FDEF-045 Function definitions: Mechanics / Current distribution `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Current distribution" of the discipline "Mechanics" (10 definitions). Keys derive from the names by lower_snake_case conversion (discipline `mechanics`, area `current_distribution`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Busbar | 3 | Rail | (1) Copper; (2) Copper rail, laminated; (3) Busbar |
| Busbar | 3 | Adapter | (1) Adapter; (2) Connection adapter; (3) Device adapter |
| Busbar | 1 | Support | (1) Support |
| Busbar | 1 | Cover | (1) Protective cover |
| Copper bundles | 1 | Copper bundle | (1) Copper bundle |
| Busbar system | 1 | Busbar system | (1) Busbar system |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Mechanics", area "Current distribution", its category and group.
### FDEF-046 Function definitions: Mechanics / Construction `[core]`
**Shall:** Seized Schematic shall provide the following categories, groups and function definitions in the area "Construction" of the discipline "Mechanics" (18 definitions). Keys derive from the names by lower_snake_case conversion (discipline `mechanics`, area `construction`).
**Details:**
| category | count | group | definitions (compact list) |
|---|---|---|---|
| Area definition | 2 | Mounting area | (1) Layout space; (2) Mounting surface |
| Area definition | 3 | Restricted area | (1) Restricted placing area; (2) Restricted cut-out area; (3) Restricted routing range [deprecated] |
| NC machining | 7 | Free drill hole | (1) Drill hole; (2) Threaded hole; (3) Rectangle; (4) Slotted hole; (5) Hexagon; (6) Octagon; (7) Outline |
| Auxiliary element | 1 | Auxiliary element | (1) Auxiliary line |
| Routing track | 1 | Routing path | (1) Routing path |
| Routing track | 1 | Wiring cut-out | (1) Wiring cut-out |
| Routing track | 1 | Routing range | (1) Routing range |
| Routing track | 1 | Curve | (1) Curve |
| Routing track | 1 | Transfer point | (1) Transfer point [deprecated] |
**Acceptance:** Each listed definition can be selected in the function dialog under discipline "Mechanics", area "Construction", its category and group.
### FDEF-047 Report form elements: Parts, device and mounting lists `[core]`
**Shall:** Seized Schematic shall let the form designer offer, for each of the following form types, exactly the data elements listed in that type's table. An element marked *indexed* repeats as numbered rows or columns (one slot per entry); an element marked *header data* may be placed in the form header band and is then evaluated once per header group. Elements of the same name listed twice for one form type are kept as two entries (second gets `_2`).
**Details:**

#### Form type `parts_list` (Parts list) - 11 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part` | Part | - | - |
| `part_placement` | Part placement | Y | - |
| `part_reference` | Part reference | - | - |
| `part_reference_manufacturer` | Part reference manufacturer | - | - |
| `part_reference_supplier` | Part reference supplier | - | - |
| `device` | Device | - | - |
| `record` | Record | - | - |
| `mounting_panel` | Mounting panel | Y | - |
| `pct_loop` | PCT loop | - | - |
| `pct_loop_function` | PCT loop function | - | - |
| `pre_planning_segment` | Pre-planning segment | Y | - |

#### Form type `summarized_parts_list` (Summarized parts list) - 12 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part` | Part | - | - |
| `part_reference_summary` | Part reference summary | - | - |
| `part_placement` | Part placement | Y | - |
| `part_reference` | Part reference | - | - |
| `part_reference_manufacturer` | Part reference manufacturer | - | - |
| `part_reference_supplier` | Part reference supplier | - | - |
| `device` | Device | - | - |
| `record` | Record | - | - |
| `mounting_panel` | Mounting panel | Y | - |
| `pct_loop` | PCT loop | - | - |
| `pct_loop_function` | PCT loop function | - | - |
| `pre_planning_segment` | Pre-planning segment | Y | - |

#### Form type `mounting_list` (Mounting list) - 9 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part` | Part | - | - |
| `part_header_object` | Part (header object) | - | Y |
| `part_placement` | Part placement | - | - |
| `part_placement_header_object` | Part placement (header object) | - | Y |
| `part_reference` | Part reference | - | - |
| `part_reference_header_object` | Part reference (header object) | - | Y |
| `device` | Device | - | - |
| `device_header_object` | Device (header object) | - | Y |
| `record` | Record | - | - |

#### Form type `manufacturer_supplier_list` (Manufacturer / supplier list) - 2 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `record` | Record | - | - |
| `manufacturer_supplier` | Manufacturer / supplier | - | - |

#### Form type `device_tag_list` (Device tag list) - 10 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `connected_plc_connection_point` | Connected PLC connection point | Y | - |
| `part` | Part | Y | - |
| `part_reference` | Part reference | Y | - |
| `device_tag` | Device tag | - | - |
| `record` | Record | - | - |
| `function` | Function | Y | - |
| `device_group_further_functions` | Device group (further functions) | Y | - |
| `pct_loop` | PCT loop | - | - |
| `pct_loop_function` | PCT loop function | - | - |
| `pre_planning_segment` | Pre-planning segment | Y | - |

#### Form type `distributed_device_list` (Distributed device list) - 5 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part` | Part | Y | Y |
| `part_reference` | Part reference | Y | Y |
| `device_tag` | Device tag | - | Y |
| `record` | Record | - | - |
| `function` | Function | - | - |

#### Form type `assembly_module_overview` (Assembly/Module Overview) - 5 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part` | Part | - | - |
| `part_header_object` | Part (header object) | - | Y |
| `part_reference` | Part reference | - | - |
| `part_reference_header_object` | Part reference (header object) | - | Y |
| `record` | Record | - | - |

#### Form type `enclosure_legend` (Enclosure legend) - 9 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `3d_model_view` | 3D model view | - | Y |
| `part` | Part | - | - |
| `part_placement` | Part placement | - | - |
| `part_reference` | Part reference | - | - |
| `device` | Device | - | - |
| `record` | Record | - | - |
| `mounting_panel` | Mounting panel | - | Y |
| `mounting_panel_part` | Mounting panel part | Y | Y |
| `mounting_panel_part_reference` | Mounting panel part reference | Y | Y |

#### Form type `cut_out_legend` (Cut-out legend) - 3 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `3d_model_view` | 3D model view | - | Y |
| `record` | Record | - | - |
| `cut_out` | Cut-out | - | - |
**Acceptance:** In the form designer, each listed form type offers the listed elements, enforces the indexed and header-data flags, and offers no other elements.
### FDEF-048 Report form elements: Connection lists and device-connection views `[core]`
**Shall:** Seized Schematic shall let the form designer offer, for each of the following form types, exactly the data elements listed in that type's table. An element marked *indexed* repeats as numbered rows or columns (one slot per entry); an element marked *header data* may be placed in the form header band and is then evaluated once per header group. Elements of the same name listed twice for one form type are kept as two entries (second gets `_2`).
**Details:**

#### Form type `connection_list` (Connection List) - 23 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `3d_part_placement_source` | 3D part placement (source) | - | - |
| `3d_part_placement_target` | 3D part placement (target) | - | - |
| `part_source` | Part (source) | Y | - |
| `part_target` | Part (target) | Y | - |
| `part_reference_source` | Part reference (source) | Y | - |
| `part_reference_target` | Part reference (target) | Y | - |
| `device_source` | Device (source) | - | - |
| `device_target` | Device (target) | - | - |
| `record` | Record | - | - |
| `cable` | Cable | - | - |
| `wire_harness` | Wire harness | - | - |
| `wire_harness_part` | Wire harness part | - | - |
| `wire_harness_part_reference` | Wire harness part reference | - | - |
| `cable_unit` | Cable unit | - | - |
| `cable_unit_part` | Cable unit part | - | - |
| `cable_unit_part_reference` | Cable unit part reference | - | - |
| `connection` | Connection | - | - |
| `connection_part` | Connection part | Y | - |
| `connection_part_assignment.source` | Connection part (assignment: source) | Y | - |
| `connection_part_assignment.target` | Connection part (assignment: target) | Y | - |
| `connection_part_reference` | Connection part reference | Y | - |
| `connection_part_reference_assignment.source` | Connection part reference (assignment: source) | Y | - |
| `connection_part_reference_assignment.target` | Connection part reference (assignment: target) | Y | - |

#### Form type `device_connection_diagram` (Device-connection diagram) - 22 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `connected_plc_connection_point` | Connected PLC connection point | - | - |
| `connection_point_external` | Connection point, external | - | - |
| `connection_point_internal` | Connection point, internal | - | - |
| `part` | Part | Y | Y |
| `part_reference` | Part reference | Y | Y |
| `device` | Device | - | Y |
| `function` | Function | - | - |
| `cable_external_level_1_3` | Cable, external 'level (1-3)' | Y | - |
| `cable_internal_level_1_3` | Cable, internal 'level (1-3)' | Y | - |
| `last_external_target` | Last external target | - | - |
| `last_internal_target` | Last internal target | - | - |
| `pct_loop` | PCT loop | - | Y |
| `pct_loop_function` | PCT loop function | - | Y |
| `connection_external_level_1_3` | Connection, external 'level (1-3)' | Y | - |
| `connection_internal_level_1_3` | Connection, internal 'level (1-3)' | Y | - |
| `pre_planning_segment` | Pre-planning segment | Y | Y |
| `target_external_connection_point_level_1_3` | Target, external, connection point 'level (1-3)' | Y | - |
| `target_external_counter_connection_level_1_3` | Target, external, counter-connection 'level (1-3)' | Y | - |
| `target_external_level_1_3` | Target, external 'level (1-3)' | Y | - |
| `target_internal_connection_point_level_1_3` | Target, internal, connection point 'level (1-3)' | Y | - |
| `target_internal_counter_connection_level_1_3` | Target, internal, counter-connection 'level (1-3)' | Y | - |
| `target_internal_level_1_3` | Target, internal 'level (1-3)' | Y | - |

#### Form type `potential_overview` (Potential overview) - 2 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `record` | Record | - | - |
| `potential` | Potential | - | - |
**Acceptance:** In the form designer, each listed form type offers the listed elements, enforces the indexed and header-data flags, and offers no other elements.
### FDEF-049 Report form elements: Cable reports `[core]`
**Shall:** Seized Schematic shall let the form designer offer, for each of the following form types, exactly the data elements listed in that type's table. An element marked *indexed* repeats as numbered rows or columns (one slot per entry); an element marked *header data* may be placed in the form header band and is then evaluated once per header group. Elements of the same name listed twice for one form type are kept as two entries (second gets `_2`).
**Details:**

#### Form type `cable_assignment_diagram` (Cable assignment diagram) - 18 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part_source` | Part (source) | Y | - |
| `part_target` | Part (target) | Y | - |
| `part_reference_source` | Part reference (source) | Y | - |
| `part_reference_target` | Part reference (target) | Y | - |
| `device_source` | Device (source) | Y | - |
| `device_target` | Device (target) | Y | - |
| `record` | Record | - | - |
| `cable` | Cable | - | - |
| `cable_part` | Cable part | Y | - |
| `cable_part_assignment.source` | Cable part (assignment: source) | Y | - |
| `cable_part_assignment.target` | Cable part (assignment: target) | Y | - |
| `cable_part_reference` | Cable part reference | Y | - |
| `cable_part_reference_assignment.source` | Cable part reference (assignment: source) | Y | - |
| `cable_part_reference_assignment.target` | Cable part reference (assignment: target) | Y | - |
| `pct_loop` | PCT loop | - | - |
| `pct_loop_function` | PCT loop function | - | - |
| `pre_planning_segment` | Pre-planning segment | Y | - |
| `pre_planning_segment_2` | Pre-planning segment | Y | - |

#### Form type `cable_connection_diagram` (Cable-connection diagram) - 24 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `cable` | Cable | - | Y |
| `cable_external_level_1_3` | Cable, external 'level (1-3)' | Y | - |
| `cable_internal_level_1_3` | Cable, internal 'level (1-3)' | Y | - |
| `cable_part` | Cable part | Y | Y |
| `cable_part_assignment.source` | Cable part (assignment: source) | Y | Y |
| `cable_part_assignment.target` | Cable part (assignment: target) | Y | Y |
| `cable_part_reference` | Cable part reference | Y | Y |
| `cable_part_reference_assignment.source` | Cable part reference (assignment: source) | Y | Y |
| `cable_part_reference_assignment.target` | Cable part reference (assignment: target) | Y | Y |
| `cable_connection` | Cable connection | - | - |
| `last_external_target` | Last external target | - | - |
| `last_internal_target` | Last internal target | - | - |
| `pct_loop` | PCT loop | - | Y |
| `pct_loop_function` | PCT loop function | - | Y |
| `connection_external_level_1_3` | Connection, external 'level (1-3)' | Y | - |
| `connection_internal_level_1_3` | Connection, internal 'level (1-3)' | Y | - |
| `pre_planning_segment` | Pre-planning segment | Y | Y |
| `pre_planning_segment_2` | Pre-planning segment | Y | Y |
| `target_external_connection_point_level_1_3` | Target, external, connection point 'level (1-3)' | Y | - |
| `target_external_counter_connection_level_1_3` | Target, external, counter-connection 'level (1-3)' | Y | - |
| `target_external_level_1_3` | Target, external 'level (1-3)' | Y | - |
| `target_internal_connection_point_level_1_3` | Target, internal, connection point 'level (1-3)' | Y | - |
| `target_internal_counter_connection_level_1_3` | Target, internal, counter-connection 'level (1-3)' | Y | - |
| `target_internal_level_1_3` | Target, internal 'level (1-3)' | Y | - |

#### Form type `cable_diagram` (Cable diagram) - 25 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part_source` | Part (source) | Y | - |
| `part_target` | Part (target) | Y | - |
| `part_reference_source` | Part reference (source) | Y | - |
| `part_reference_target` | Part reference (target) | Y | - |
| `device_source` | Device (source) | - | - |
| `device_target` | Device (target) | - | - |
| `record` | Record | - | - |
| `cable` | Cable | - | Y |
| `cable_part` | Cable part | Y | Y |
| `cable_part_assignment.source` | Cable part (assignment: source) | Y | Y |
| `cable_part_assignment.target` | Cable part (assignment: target) | Y | Y |
| `cable_part_reference` | Cable part reference | Y | Y |
| `cable_part_reference_assignment.source` | Cable part reference (assignment: source) | Y | Y |
| `cable_part_reference_assignment.target` | Cable part reference (assignment: target) | Y | Y |
| `cable_connection` | Cable connection | - | - |
| `pct_loop` | PCT loop | - | Y |
| `pct_loop_function` | PCT loop function | - | Y |
| `connection_part` | Connection part | Y | - |
| `connection_part_assignment.source` | Connection part (assignment: source) | Y | - |
| `connection_part_assignment.target` | Connection part (assignment: target) | Y | - |
| `connection_part_reference` | Connection part reference | Y | - |
| `connection_part_reference_assignment.source` | Connection part reference (assignment: source) | Y | - |
| `connection_part_reference_assignment.target` | Connection part reference (assignment: target) | Y | - |
| `pre_planning_segment` | Pre-planning segment | Y | Y |
| `pre_planning_segment_2` | Pre-planning segment | Y | Y |

#### Form type `cable_overview` (Cable overview) - 18 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part_source` | Part (source) | Y | - |
| `part_target` | Part (target) | Y | - |
| `part_reference_source` | Part reference (source) | Y | - |
| `part_reference_target` | Part reference (target) | Y | - |
| `device_source` | Device (source) | Y | - |
| `device_target` | Device (target) | Y | - |
| `record` | Record | - | - |
| `cable` | Cable | - | - |
| `cable_part` | Cable part | Y | - |
| `cable_part_assignment.source` | Cable part (assignment: source) | Y | - |
| `cable_part_assignment.target` | Cable part (assignment: target) | Y | - |
| `cable_part_reference` | Cable part reference | Y | - |
| `cable_part_reference_assignment.source` | Cable part reference (assignment: source) | Y | - |
| `cable_part_reference_assignment.target` | Cable part reference (assignment: target) | Y | - |
| `pct_loop` | PCT loop | - | - |
| `pct_loop_function` | PCT loop function | - | - |
| `pre_planning_segment` | Pre-planning segment | Y | - |
| `pre_planning_segment_2` | Pre-planning segment | Y | - |

#### Form type `conduit_line_plan` (Conduit / line plan) - 12 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part` | Part | Y | Y |
| `part_reference` | Part reference | Y | Y |
| `device_source` | Device (source) | - | - |
| `device_target` | Device (target) | - | - |
| `record` | Record | - | - |
| `conduit_line` | Conduit / line | - | Y |
| `pct_loop` | PCT loop | - | Y |
| `pct_loop_function` | PCT loop function | - | Y |
| `connection` | Connection | - | - |
| `connection_part` | Connection part | Y | - |
| `connection_part_reference` | Connection part reference | Y | - |
| `pre_planning_segment` | Pre-planning segment | Y | Y |
**Acceptance:** In the form designer, each listed form type offers the listed elements, enforces the indexed and header-data flags, and offers no other elements.
### FDEF-050 Report form elements: Terminal reports `[core]`
**Shall:** Seized Schematic shall let the form designer offer, for each of the following form types, exactly the data elements listed in that type's table. An element marked *indexed* repeats as numbered rows or columns (one slot per entry); an element marked *header data* may be placed in the form header band and is then evaluated once per header group. Elements of the same name listed twice for one form type are kept as two entries (second gets `_2`).
**Details:**

#### Form type `terminal_diagram` (Terminal diagram) - 41 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `connected_plc_connection_point` | Connected PLC connection point | - | - |
| `record` | Record | - | - |
| `main_terminal` | Main terminal | - | - |
| `main_terminal_part` | Main terminal part | Y | - |
| `main_terminal_part_reference` | Main terminal part reference | Y | - |
| `cable_chart_data_area_external` | Cable chart data area external | Y | - |
| `cable_chart_data_area_internal` | Cable chart data area internal | Y | - |
| `cable_chart_data_area_via_connection_point` | Cable chart data area via connection point | Y | - |
| `cable_chart_data_area_via_form_position` | Cable chart data area via form position | Y | - |
| `cable_chart_header` | Cable chart header | - | Y |
| `cable_chart_header_external` | Cable chart header external | Y | Y |
| `cable_chart_header_external.counter_target` | Cable chart header external: Counter target | Y | Y |
| `cable_chart_header_internal` | Cable chart header internal | Y | Y |
| `cable_chart_header_internal.counter_target` | Cable chart header internal: Counter target | Y | Y |
| `cable_chart_header_via_connection_point` | Cable chart header via connection point | Y | Y |
| `cable_chart_header_via_form_position` | Cable chart header via form position | Y | Y |
| `cable_chart_header.counter_target` | Cable chart header: Counter target | - | Y |
| `terminal` | Terminal | - | - |
| `terminal_connection_point_external` | Terminal connection point external | - | - |
| `terminal_connection_point_internal` | Terminal connection point internal | - | - |
| `terminal_parts` | Terminal parts | Y | - |
| `terminal_part_reference` | Terminal part reference | Y | - |
| `terminal_strip` | Terminal strip | - | Y |
| `terminal_strip_parts` | Terminal strip parts | Y | Y |
| `terminal_strip_part_reference` | Terminal strip part reference | Y | Y |
| `pct_loop` | PCT loop | - | Y |
| `pct_loop_function` | PCT loop function | - | Y |
| `connection_cable_external` | Connection / cable external | Y | - |
| `connection_cable_internal` | Connection / cable internal | Y | - |
| `connection_cable_via_connection_point` | Connection / cable via connection point | Y | - |
| `connection_cable_via_form_position` | Connection / cable via form position | Y | - |
| `connection_external` | Connection, external | Y | - |
| `connection_internal` | Connection, internal | Y | - |
| `connection_via_connection_point` | Connection via connection point | Y | - |
| `connection_via_form_position` | Connection via form position | Y | - |
| `pre_planning_segment` | Pre-planning segment | Y | Y |
| `pre_planning_segment_2` | Pre-planning segment | Y | Y |
| `target_external` | Target external | Y | - |
| `target_internal` | Target internal | Y | - |
| `target_via_connection_point` | Target via connection point | Y | - |
| `target_via_form_position` | Target via form position | Y | - |

#### Form type `terminal_connection_diagram` (Terminal-connection diagram) - 25 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `connected_plc_connection_point` | Connected PLC connection point | - | - |
| `cable_external_level_1_3` | Cable, external 'level (1-3)' | Y | - |
| `cable_internal_level_1_3` | Cable, internal 'level (1-3)' | Y | - |
| `terminal` | Terminal | - | - |
| `terminal_connection_point_external` | Terminal connection point external | - | - |
| `terminal_connection_point_internal` | Terminal connection point internal | - | - |
| `terminal_parts` | Terminal parts | Y | - |
| `terminal_part_reference` | Terminal part reference | Y | - |
| `terminal_strip` | Terminal strip | - | Y |
| `terminal_strip_parts` | Terminal strip parts | Y | Y |
| `terminal_strip_part_reference` | Terminal strip part reference | Y | Y |
| `last_external_target` | Last external target | - | - |
| `last_internal_target` | Last internal target | - | - |
| `pct_loop` | PCT loop | - | Y |
| `pct_loop_function` | PCT loop function | - | Y |
| `connection_external_level_1_3` | Connection, external 'level (1-3)' | Y | - |
| `connection_internal_level_1_3` | Connection, internal 'level (1-3)' | Y | - |
| `pre_planning_segment` | Pre-planning segment | Y | Y |
| `pre_planning_segment_2` | Pre-planning segment | Y | Y |
| `target_external_connection_point_level_1_3` | Target, external, connection point 'level (1-3)' | Y | - |
| `target_external_counter_connection_level_1_3` | Target, external, counter-connection 'level (1-3)' | Y | - |
| `target_external_level_1_3` | Target, external 'level (1-3)' | Y | - |
| `target_internal_connection_point_level_1_3` | Target, internal, connection point 'level (1-3)' | Y | - |
| `target_internal_counter_connection_level_1_3` | Target, internal, counter-connection 'level (1-3)' | Y | - |
| `target_internal_level_1_3` | Target, internal 'level (1-3)' | Y | - |

#### Form type `terminal_line_up_diagram` (Terminal line-up diagram) - 14 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `terminal` | Terminal | - | - |
| `terminal_parts` | Terminal parts | Y | - |
| `terminal_parts_by_product_subgroups` | Terminal parts by product subgroups | Y | - |
| `terminal_part_reference` | Terminal part reference | Y | - |
| `terminal_part_reference_by_product_subgroups` | Terminal part reference by product subgroups | Y | - |
| `terminal_strip` | Terminal strip | - | Y |
| `terminal_strip_parts` | Terminal strip parts | Y | Y |
| `terminal_strip_parts_by_product_subgroups` | Terminal strip parts by product subgroups | Y | Y |
| `terminal_strip_part_reference` | Terminal strip part reference | Y | Y |
| `terminal_strip_part_reference_by_product_subgroups` | Terminal strip part reference by product subgroups | Y | Y |
| `pct_loop` | PCT loop | - | Y |
| `pct_loop_function` | PCT loop function | - | Y |
| `pre_planning_segment` | Pre-planning segment | Y | Y |
| `pre_planning_segment_2` | Pre-planning segment | Y | Y |

#### Form type `terminal_strip_overview` (Terminal-strip overview) - 9 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `record` | Record | - | - |
| `terminal_strip` | Terminal strip | - | - |
| `terminal_strip_parts` | Terminal strip parts | Y | - |
| `terminal_strip_part_reference` | Terminal strip part reference | Y | - |
| `pct_loop` | PCT loop | - | - |
| `pct_loop_function` | PCT loop function | - | - |
| `pre_planning_segment` | Pre-planning segment | Y | - |
| `target_external` | Target external | - | - |
| `target_internal` | Target internal | - | - |
**Acceptance:** In the form designer, each listed form type offers the listed elements, enforces the indexed and header-data flags, and offers no other elements.
### FDEF-051 Report form elements: Plug and pin reports `[core]`
**Shall:** Seized Schematic shall let the form designer offer, for each of the following form types, exactly the data elements listed in that type's table. An element marked *indexed* repeats as numbered rows or columns (one slot per entry); an element marked *header data* may be placed in the form header band and is then evaluated once per header group. Elements of the same name listed twice for one form type are kept as two entries (second gets `_2`).
**Details:**

#### Form type `plug_diagram` (Plug diagram) - 53 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `connected_plc_connection_point` | Connected PLC connection point | - | - |
| `female_pin_end` | Female pin end | - | Y |
| `female_pin_end.connected_plc_connection_point` | Female pin end: Connected PLC connection point | - | - |
| `female_pin_end.cable_chart_data_area` | Female pin end: Cable chart data area | Y | - |
| `female_pin_end.plug_part` | Female pin end: Plug part | Y | Y |
| `female_pin_end.plug_part_reference` | Female pin end: Plug part reference | Y | Y |
| `female_pin_end.pin` | Female pin end: Pin | - | - |
| `female_pin_end.pin_part` | Female pin end: Pin part | Y | - |
| `female_pin_end.pin_part_reference` | Female pin end: Pin part reference | Y | - |
| `female_pin_end.connection` | Female pin end: Connection | Y | - |
| `female_pin_end.connection_cable` | Female pin end: Connection / cable | Y | - |
| `female_pin_end.target` | Female pin end: Target | Y | - |
| `record` | Record | - | - |
| `cable_chart_data_area_external` | Cable chart data area external | Y | - |
| `cable_chart_data_area_internal` | Cable chart data area internal | Y | - |
| `cable_chart_data_area_via_form_position` | Cable chart data area via form position | Y | - |
| `cable_chart_header` | Cable chart header | - | Y |
| `cable_chart_header_external` | Cable chart header external | Y | Y |
| `cable_chart_header_external.counter_target` | Cable chart header external: Counter target | Y | Y |
| `cable_chart_header_internal` | Cable chart header internal | Y | Y |
| `cable_chart_header_internal.counter_target` | Cable chart header internal: Counter target | Y | Y |
| `cable_chart_header_via_form_position` | Cable chart header via form position | Y | Y |
| `cable_chart_header.counter_target` | Cable chart header: Counter target | - | Y |
| `pct_loop` | PCT loop | - | Y |
| `pct_loop_function` | PCT loop function | - | Y |
| `plug` | Plug | - | Y |
| `plug_part` | Plug part | Y | Y |
| `plug_part_reference` | Plug part reference | Y | Y |
| `pin` | Pin | - | - |
| `pin_part` | Pin part | Y | - |
| `pin_part_reference` | Pin part reference | Y | - |
| `male_pin_end` | Male pin end | - | Y |
| `male_pin_end.connected_plc_connection_point` | Male pin end: Connected PLC connection point | - | - |
| `male_pin_end.cable_chart_data_area` | Male pin end: Cable chart data area | Y | - |
| `male_pin_end.plug_part` | Male pin end: Plug part | Y | Y |
| `male_pin_end.plug_part_reference` | Male pin end: Plug part reference | Y | Y |
| `male_pin_end.pin` | Male pin end: Pin | - | - |
| `male_pin_end.pin_part` | Male pin end: Pin part | Y | - |
| `male_pin_end.pin_part_reference` | Male pin end: Pin part reference | Y | - |
| `male_pin_end.connection` | Male pin end: Connection | Y | - |
| `male_pin_end.connection_cable` | Male pin end: Connection / cable | Y | - |
| `male_pin_end.target` | Male pin end: Target | Y | - |
| `connection_cable_external` | Connection / cable external | Y | - |
| `connection_cable_internal` | Connection / cable internal | Y | - |
| `connection_cable_via_form_position` | Connection / cable via form position | Y | - |
| `connection_external` | Connection, external | Y | - |
| `connection_internal` | Connection, internal | Y | - |
| `connection_via_form_position` | Connection via form position | Y | - |
| `pre_planning_segment` | Pre-planning segment | Y | Y |
| `pre_planning_segment_2` | Pre-planning segment | Y | Y |
| `target_external` | Target external | Y | - |
| `target_internal` | Target internal | Y | - |
| `target_via_form_position` | Target via form position | Y | - |

#### Form type `plug_overview` (Plug overview) - 11 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part` | Part | Y | - |
| `part_reference` | Part reference | Y | - |
| `record` | Record | - | - |
| `pct_loop` | PCT loop | - | - |
| `pct_loop_function` | PCT loop function | - | - |
| `plug` | Plug | - | - |
| `plug_counterpiece` | Plug counterpiece | - | - |
| `pre_planning_segment` | Pre-planning segment | Y | - |
| `pre_planning_segment_2` | Pre-planning segment | Y | - |
| `target_external` | Target external | - | - |
| `target_internal` | Target internal | - | - |

#### Form type `pin_connection_diagram` (Pin-connection diagram) - 21 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `connected_plc_connection_point` | Connected PLC connection point | - | - |
| `part` | Part | Y | Y |
| `part_reference` | Part reference | Y | Y |
| `cable_external_level_1_3` | Cable, external 'level (1-3)' | Y | - |
| `cable_internal_level_1_3` | Cable, internal 'level (1-3)' | Y | - |
| `last_external_target` | Last external target | - | - |
| `last_internal_target` | Last internal target | - | - |
| `pct_loop` | PCT loop | - | Y |
| `pct_loop_function` | PCT loop function | - | Y |
| `plug` | Plug | - | Y |
| `plug_counterpiece` | Plug counterpiece | - | Y |
| `pin` | Pin | - | - |
| `connection_external_level_1_3` | Connection, external 'level (1-3)' | Y | - |
| `connection_internal_level_1_3` | Connection, internal 'level (1-3)' | Y | - |
| `pre_planning_segment` | Pre-planning segment | Y | Y |
| `target_external_connection_point_level_1_3` | Target, external, connection point 'level (1-3)' | Y | - |
| `target_external_counter_connection_level_1_3` | Target, external, counter-connection 'level (1-3)' | Y | - |
| `target_external_level_1_3` | Target, external 'level (1-3)' | Y | - |
| `target_internal_connection_point_level_1_3` | Target, internal, connection point 'level (1-3)' | Y | - |
| `target_internal_counter_connection_level_1_3` | Target, internal, counter-connection 'level (1-3)' | Y | - |
| `target_internal_level_1_3` | Target, internal 'level (1-3)' | Y | - |
**Acceptance:** In the form designer, each listed form type offers the listed elements, enforces the indexed and header-data flags, and offers no other elements.
### FDEF-052 Report form elements: PLC reports `[core]`
**Shall:** Seized Schematic shall let the form designer offer, for each of the following form types, exactly the data elements listed in that type's table. An element marked *indexed* repeats as numbered rows or columns (one slot per entry); an element marked *header data* may be placed in the form header band and is then evaluated once per header group. Elements of the same name listed twice for one form type are kept as two entries (second gets `_2`).
**Details:**

#### Form type `plc_address_overview` (PLC address overview) - 6 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `record` | Record | - | - |
| `pct_loop` | PCT loop | - | - |
| `pct_loop_function` | PCT loop function | - | - |
| `plc_addresses` | PLC addresses | - | - |
| `plc_connection_point` | PLC connection point | Y | - |
| `pre_planning_segment` | Pre-planning segment | Y | - |

#### Form type `plc_card_overview` (PLC card overview) - 10 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `connected_sensor_actuator_per_connection_point` | Connected sensor / actuator per connection point | Y | - |
| `part` | Part | Y | - |
| `part_reference` | Part reference | Y | - |
| `record` | Record | - | - |
| `pct_loop` | PCT loop | - | - |
| `pct_loop_function` | PCT loop function | - | - |
| `plc_connection_point` | PLC connection point | Y | - |
| `plc_card` | PLC card | - | - |
| `plc_card_communication_unit` | PLC card communication unit | Y | - |
| `pre_planning_segment` | Pre-planning segment | Y | - |

#### Form type `plc_diagram` (PLC diagram) - 19 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `connected_sensor_actuator` | Connected sensor / actuator | - | - |
| `part` | Part | Y | Y |
| `part_reference` | Part reference | Y | Y |
| `record` | Record | - | - |
| `pct_loop` | PCT loop | - | - |
| `pct_loop_header_object` | PCT loop (header object) | - | Y |
| `pct_loop_header_object_2` | PCT loop (header object) | - | Y |
| `pct_loop_function` | PCT loop function | - | - |
| `pct_loop_function_header_object` | PCT loop function (header object) | - | Y |
| `pct_loop_function_header_object_2` | PCT loop function (header object) | - | Y |
| `plc_connection_point` | PLC connection point | - | - |
| `plc_card` | PLC card | - | Y |
| `plc_card_communication_unit` | PLC card communication unit | Y | Y |
| `connection` | Connection | Y | - |
| `connection_cable` | Connection / cable | Y | - |
| `pre_planning_segment` | Pre-planning segment | Y | - |
| `pre_planning_segment_header_object` | Pre-planning segment (header object) | Y | Y |
| `pre_planning_segment_header_object_2` | Pre-planning segment (header object) | Y | Y |
| `target` | Target | Y | - |
**Acceptance:** In the form designer, each listed form type offers the listed elements, enforces the indexed and header-data flags, and offers no other elements.
### FDEF-053 Report form elements: Pre-planning reports `[core]`
**Shall:** Seized Schematic shall let the form designer offer, for each of the following form types, exactly the data elements listed in that type's table. An element marked *indexed* repeats as numbered rows or columns (one slot per entry); an element marked *header data* may be placed in the form header band and is then evaluated once per header group. Elements of the same name listed twice for one form type are kept as two entries (second gets `_2`).
**Details:**

#### Form type `pre_planning_planning_object_overview` (Pre-planning: Planning object overview) - 26 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part` | Part | Y | - |
| `part_reference` | Part reference | Y | - |
| `device` | Device | - | - |
| `record` | Record | - | - |
| `function` | Function | Y | - |
| `cable_planning_object` | Cable planning object | Y | - |
| `planning_object` | Planning object | - | - |
| `placement_pandi_diagram` | Placement P&I diagram | Y | - |
| `placement_pre_planning` | Placement pre-planning | - | - |
| `pct_loop` | PCT loop | - | - |
| `pct_loop_function` | PCT loop function | - | - |
| `source_segment` | Source segment | - | - |
| `pipe_class` | Pipe class | - | - |
| `piping_definition` | Piping definition | Y | - |
| `piping_planning_object` | Piping planning object | Y | - |
| `page` | Page | Y | - |
| `plc_addresses` | PLC addresses | Y | - |
| `sps_anschluss` | SPS-Anschluss | Y | - |
| `substance` | Substance | - | - |
| `structure_segment_hierarchical` | Structure segment hierarchical | Y | - |
| `superior_segment` | Superior segment | - | - |
| `superior_structure_segment` | Superior structure segment | - | - |
| `subordinate_segment` | Subordinate segment | Y | - |
| `linked_with_superior_segments` | Linked with superior segments | Y | - |
| `linked_segments` | Linked segments | Y | - |
| `target_segment` | Target segment | - | - |

#### Form type `pre_planning_planning_object_plan` (Pre-planning: Planning object plan) - 36 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part` | Part | Y | - |
| `part_header_object` | Part (header object) | Y | Y |
| `part_reference` | Part reference | Y | - |
| `part_reference_header_object` | Part reference (header object) | Y | Y |
| `device` | Device | - | - |
| `device_header_object` | Device (header object) | - | Y |
| `record` | Record | - | - |
| `function` | Function | Y | - |
| `function_header_object` | Function (header object) | Y | Y |
| `planning_object` | Planning object | - | - |
| `planning_object_header_object` | Planning object (header object) | - | Y |
| `placement_pandi_diagram` | Placement P&I diagram | Y | - |
| `placement_pandi_diagram_header_object` | Placement P&I diagram (header object) | Y | Y |
| `placement_pre_planning` | Placement pre-planning | - | - |
| `placement_pre_planning_header_object` | Placement pre-planning (header object) | - | Y |
| `pct_loop_header_object` | PCT loop (header object) | - | Y |
| `pct_loop_function_header_object` | PCT loop function (header object) | - | Y |
| `source_segment` | Source segment | - | - |
| `source_segment_header_object` | Source segment (header object) | - | Y |
| `pipe_class_header_object` | Pipe class (header object) | - | Y |
| `piping_definition` | Piping definition | Y | - |
| `piping_definition_header_object` | Piping definition (header object) | Y | Y |
| `piping_planning_object` | Piping planning object | Y | - |
| `piping_planning_object_header_object` | Piping planning object (header object) | Y | Y |
| `page` | Page | Y | Y |
| `plc_addresses` | PLC addresses | Y | - |
| `plc_addresses_header_object` | PLC addresses (header object) | Y | Y |
| `sps_anschluss` | SPS-Anschluss | Y | - |
| `sps_anschluss_kopfobjekt` | SPS-Anschluss (Kopfobjekt) | Y | Y |
| `substance_header_object` | Substance (header object) | - | Y |
| `structure_segment_hierarchical` | Structure segment hierarchical | Y | Y |
| `superior_segment_header_object` | Superior segment (header object) | - | Y |
| `linked_with_superior_segments` | Linked with superior segments | Y | Y |
| `linked_segments` | Linked segments | Y | Y |
| `target_segment` | Target segment | - | - |
| `target_segment_header_object` | Target segment (header object) | - | Y |

#### Form type `pre_planning_segment_template_overview` (Pre-planning: Segment template overview) - 3 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part` | Part | Y | - |
| `record` | Record | - | - |
| `segment_template` | Segment template | - | - |

#### Form type `pre_planning_segment_template_plan` (Pre-planning: Segment template plan) - 8 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part` | Part | Y | Y |
| `part_reference` | Part reference | Y | - |
| `device` | Device | - | - |
| `record` | Record | - | - |
| `function` | Function | Y | - |
| `planning_object` | Planning object | - | - |
| `segment_template` | Segment template | - | Y |
| `plc_addresses` | PLC addresses | Y | - |

#### Form type `pre_planning_structure_segment_overview` (Pre-planning: Structure segment overview) - 7 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `record` | Record | - | - |
| `placement_pre_planning` | Placement pre-planning | - | - |
| `page` | Page | Y | - |
| `structure_segment` | Structure segment | - | - |
| `structure_segment_hierarchical` | Structure segment hierarchical | Y | - |
| `linked_with_superior_segments` | Linked with superior segments | Y | - |
| `linked_segments` | Linked segments | Y | - |

#### Form type `pre_planning_structure_segment_plan` (Pre-planning: Structure segment plan) - 15 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part` | Part | Y | - |
| `part_reference` | Part reference | Y | - |
| `device` | Device | - | - |
| `record` | Record | - | - |
| `function` | Function | Y | - |
| `placement_pandi_diagram` | Placement P&I diagram | Y | - |
| `placement_pre_planning` | Placement pre-planning | - | - |
| `placement_pre_planning_header_object` | Placement pre-planning (header object) | - | Y |
| `page` | Page | Y | Y |
| `plc_addresses` | PLC addresses | Y | - |
| `structure_segment_header_object` | Structure segment (header object) | - | Y |
| `structure_segment_planning_object` | Structure segment / Planning object | - | - |
| `structure_segment_hierarchical` | Structure segment hierarchical | Y | Y |
| `linked_with_superior_segments` | Linked with superior segments | Y | Y |
| `linked_segments` | Linked segments | Y | Y |

#### Form type `pre_planning_pipe_class_overview` (Pre-planning: Pipe class overview) - 2 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `record` | Record | - | - |
| `pipe_class` | Pipe class | - | - |

#### Form type `pre_planning_substance_overview` (Pre-planning: Substance overview) - 2 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `record` | Record | - | - |
| `substance` | Substance | - | - |

#### Form type `pandi_diagram_piping_overview` (P&I diagram: Piping overview) - 11 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `device` | Device | Y | - |
| `device_source` | Device (source) | Y | - |
| `device_target` | Device (target) | Y | - |
| `record` | Record | - | - |
| `pct_loop` | PCT loop | - | - |
| `pct_loop_2` | PCT loop | - | - |
| `pct_loop_function` | PCT loop function | - | - |
| `pipe_class` | Pipe class | - | - |
| `piping` | Piping | - | - |
| `piping_planning_object` | Piping planning object | - | - |
| `substance` | Substance | - | - |
**Acceptance:** In the form designer, each listed form type offers the listed elements, enforces the indexed and header-data flags, and offers no other elements.
### FDEF-054 Report form elements: Topology reports `[core]`
**Shall:** Seized Schematic shall let the form designer offer, for each of the following form types, exactly the data elements listed in that type's table. An element marked *indexed* repeats as numbered rows or columns (one slot per entry); an element marked *header data* may be placed in the form header band and is then evaluated once per header group. Elements of the same name listed twice for one form type are kept as two entries (second gets `_2`).
**Details:**

#### Form type `topology_routed_cables_connections` (Topology: Routed cables / connections) - 13 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part_source` | Part (source) | Y | - |
| `part_target` | Part (target) | Y | - |
| `part_reference_source` | Part reference (source) | Y | - |
| `part_reference_target` | Part reference (target) | Y | - |
| `device_source` | Device (source) | Y | - |
| `device_target` | Device (target) | Y | - |
| `cable_connection` | Cable / connection | - | - |
| `cable_connection_part` | Cable / Connection part | Y | - |
| `cable_connection_part_assignment.source` | Cable / Connection part (assignment: source) | Y | - |
| `cable_connection_part_assignment.target` | Cable / Connection part (assignment: target) | Y | - |
| `cable_connection_part_reference` | Cable / Connection part reference | Y | - |
| `cable_connection_part_reference_assignment.source` | Cable / Connection part reference (assignment: source) | Y | - |
| `cable_connection_part_reference_assignment.target` | Cable / Connection part reference (assignment: target) | Y | - |

#### Form type `topology_routing_path_diagram` (Topology: Routing path diagram) - 12 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `device_source` | Device (source) | Y | - |
| `device_target` | Device (target) | Y | - |
| `cable_connection` | Cable / connection | - | - |
| `cable_connection_part` | Cable / Connection part | Y | - |
| `cable_connection_part_assignment.source` | Cable / Connection part (assignment: source) | Y | - |
| `cable_connection_part_assignment.target` | Cable / Connection part (assignment: target) | Y | - |
| `cable_connection_part_reference` | Cable / Connection part reference | Y | - |
| `cable_connection_part_reference_assignment.source` | Cable / Connection part reference (assignment: source) | Y | - |
| `cable_connection_part_reference_assignment.target` | Cable / Connection part reference (assignment: target) | Y | - |
| `routing_path_topology` | Routing path (topology) | - | Y |
| `routing_path_part_topology` | Routing path part (topology) | Y | Y |
| `routing_path_part_reference_topology` | Routing path part reference (topology) | Y | Y |

#### Form type `topology_routing_path_list` (Topology: Routing path list) - 10 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `part_source` | Part (source) | Y | - |
| `part_target` | Part (target) | Y | - |
| `part_reference_source` | Part reference (source) | Y | - |
| `part_reference_target` | Part reference (target) | Y | - |
| `device_source` | Device (source) | - | - |
| `device_target` | Device (target) | - | - |
| `record` | Record | - | - |
| `routing_path_topology` | Routing path (topology) | - | - |
| `routing_path_part_topology` | Routing path part (topology) | Y | - |
| `routing_path_part_reference_topology` | Routing path part reference (topology) | Y | - |
**Acceptance:** In the form designer, each listed form type offers the listed elements, enforces the indexed and header-data flags, and offers no other elements.
### FDEF-055 Report form elements: Project documentation reports `[core]`
**Shall:** Seized Schematic shall let the form designer offer, for each of the following form types, exactly the data elements listed in that type's table. An element marked *indexed* repeats as numbered rows or columns (one slot per entry); an element marked *header data* may be placed in the form header band and is then evaluated once per header group. Elements of the same name listed twice for one form type are kept as two entries (second gets `_2`).
**Details:**

#### Form type `forms_documentation` (Forms documentation) - 2 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `record` | Record | - | - |
| `form` | Form | - | - |

#### Form type `plot_frame_documentation` (Plot frame documentation) - 2 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `record` | Record | - | - |
| `plot_frame` | Plot frame | - | - |

#### Form type `project_options_overview` (Project options overview) - 4 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `record` | Record | - | - |
| `placeholder_object` | Placeholder object | Y | - |
| `project_option` | Project option | - | - |
| `project_option_section` | Project option section | Y | - |

#### Form type `revision_overview` (Revision overview) - 3 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `record` | Record | - | - |
| `project` | Project | - | - |
| `page` | Page | - | - |

#### Form type `functional_diagram` (Functional diagram) - 4 data elements

The graphical report type of RPT-015 (operational sequence sheets, GED-087): one record per device, its main
function, with the device tag, function text and the ten states.

| key | data element | indexed | header data |
|---|---|---|---|
| `record` | Record | - | - |
| `device` | Device | - | - |
| `project` | Project | - | - |
| `page` | Page | - | - |

#### Form type `structure_identifier_overview` (Structure identifier overview) - 10 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `higher_level_function_number` | Higher-level function number | - | - |
| `installation_site` | Installation site | - | - |
| `user_defined_structure` | User-defined structure | - | - |
| `record` | Record | - | - |
| `document_type` | Document type | - | - |
| `functional_assignment` | Functional assignment | - | - |
| `function_designation` | Function designation | - | - |
| `location_designation` | Location designation | - | - |
| `product` | Product | - | - |
| `structure_identifier` | Structure identifier | - | - |

#### Form type `symbol_overview` (Symbol overview) - 4 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `record` | Record | - | - |
| `symbol` | Symbol | - | - |
| `symbol_library` | Symbol library | - | Y |
| `variants_all_variants` | Variants (all variants) | - | - |

#### Form type `table_of_contents` (Table of contents) - 6 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `record` | Record | - | - |
| `pct_loop` | PCT loop | - | - |
| `pct_loop_function` | PCT loop function | - | - |
| `project` | Project | - | - |
| `page` | Page | - | - |
| `pre_planning_segment` | Pre-planning segment | Y | - |

#### Form type `placeholder_object_overview` (Placeholder object overview) - 5 data elements

| key | data element | indexed | header data |
|---|---|---|---|
| `device` | Device | - | - |
| `record` | Record | - | - |
| `placeholder_object` | Placeholder object | - | - |
| `page` | Page | - | - |
| `value_set_table` | Value set table | - | - |
**Acceptance:** In the form designer, each listed form type offers the listed elements, enforces the indexed and header-data flags, and offers no other elements.
### FDEF-056 Parts package root element `[core]`
**Shall:** Seized Schematic shall read and write parts exchange files whose root element is `parts-package` with the attributes below. On import, a missing `length_unit` shall be taken as millimetres, and a `package_kind` other than the supported one shall produce a warning, not an error.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part_count` | Number of part records contained in the file | integer | - | - | computed |
| `length_unit` | Unit in which every length in the file is expressed (mm by default, inch allowed) | text | - | - | - |
| `weight_unit` | Unit in which every weight in the file is expressed | text | - | - | - |
| `package_kind` | Identifier of the parts-database flavour; only one flavour is defined | text | - | - | - |
| `build_number` | Build of the exporting program at export time (optional) | text | - | - | computed |
| `app_version` | Version label of the exporting program | text | - | - | computed |
**Acceptance:** A file with the root element and these attributes imports without warnings; a file lacking `length_unit` imports with millimetres.
### FDEF-057 Parts exchange element tree `[core]`
**Shall:** Seized Schematic shall use the following XML elements, nested as shown, for the parts exchange format. Attribute names are the lower_snake_case keys of the property tables in the following requirements; every property table names its element. Unknown elements and attributes shall be skipped with a warning to allow forward compatibility.
**Details:**
| element | parent | purpose |
|---|---|---|
| `parts-package` | root | Container for the whole exchange file |
| `part` | parts-package | One part, assembly or module record (base record) |
| `variant` | part | Alternative version of a part sharing most properties |
| `free-property` | part, variant | Display-oriented extra property (caption, value, unit) |
| `user-property` | part, variant | Extra property bound to a project-defined property definition |
| `attribute-item` | part, variant | Entry of a custom attribute list |
| `function-template` | part, variant | Minimal property set of one function of the device |
| `assembly-item` | part, variant | Member of an assembly (one per part number) |
| `module-item` | part, variant | Member of a module (may span several device tags) |
| `keep-out-area` | part, variant | Rectangular area on a mounting surface that must stay free |
| `door-item` | part, variant | Door fitted to an enclosure part |
| `panel-item` | part, variant | Mounting panel fitted inside an enclosure part |
| `rail-item` | part, variant | Mounting rail fitted inside an enclosure part |
| `safety-value` | part, variant | Safety-related characteristic row (levels, reliability figures) |
| `accessory-item` | part, variant | Direct accessory assignment |
| `accessory-list` | parts-package | Named reusable list of accessories |
| `accessory-list-item` | accessory-list | Entry of an accessory list |
| `accessory-placement` | parts-package | Named placement rule set for accessories |
| `accessory-placement-item` | accessory-placement | One mounting variant of an accessory placement |
| `drilling-pattern` | parts-package | Named hole and cut-out layout |
| `drilling-pattern-item` | drilling-pattern | One hole, slot or outline in the pattern |
| `drilling-pattern-ref-item` | part, variant | Offset of a referenced drilling pattern placed on a part |
| `connection-pattern` | parts-package | Named connection point pattern |
| `connection-pattern-item` | connection-pattern | One 3D connection point in the pattern |
| `address` | parts-package | Manufacturer, supplier or customer address record |
| `property-definition` | parts-package | Definition of a user-defined property |
**Acceptance:** A file containing every element of the tree round-trips through import and export without loss.
### FDEF-058 Part properties: Identification, commercial and logistics data `[core]`
**Shall:** Seized Schematic shall provide the following properties (135 entries) on the exchange element `part` and `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `title` | Free-form entry for title | text | - | - | - |
| `part_is_accessory` | Part is meant only as an add-on to another part | boolean | - | - | - |
| `part_designation` | Designation within part | ml_text | - | ×3 | - |
| `part_number` | Unique catalog number identifying the part (base record only) | text | - | - | - |
| `part_variant_description` | Descriptive text distinguishing this variant | ml_text | - | - | - |
| `designed_as_maintenance_repair_switch` | Yes/no indicator: designed as maintenance / repair switch | boolean | - | - | - |
| `discontinued_part` | Marks parts no longer offered by the maker | boolean | - | - | - |
| `break_up_assembly_during_part_selection` | Yes/no indicator: break up assembly during part selection | boolean | - | - | - |
| `procurement` | Free-form entry for procurement | text | - | - | - |
| `description` | Long descriptive text of the part | ml_text | - | - | - |
| `description_address` | Language-dependent wording for description (address) | ml_text | - | - | - |
| `description_accessory_list` | Language-dependent wording for description (Accessory list) | ml_text | - | - | - |
| `description_accessory_placement` | Language-dependent wording for description (accessory placement) | ml_text | - | - | - |
| `order_number` | Number used when ordering the part from its maker | text | - | - | - |
| `designation_of_the_measurement_method` | Language-dependent wording for designation of the measurement method | ml_text | - | - | - |
| `record_type` | Whether the record is a component, an assembly or a module | integer | - | - | - |
| `e_mail` | E-mail address | text | - | - | - |
| `erp_pdm_number` | Free-form entry for ERP / PDM number | text | - | ×10 | - |
| `erp_pdm_number_description` | Description within ERP / PDM number | ml_text | - | ×10 | - |
| `effective_delivery_amount` | Value with unit for effective delivery amount | quantity | Quantity | - | - |
| `mounting_configuration` | Language-dependent wording for mounting configuration | ml_text | - | - | - |
| `unique_part_id` | Globally unique identifier for the part record | text | - | - | computed |
| `unique_external_part_id` | Free-form entry for unique external part ID | text | - | - | computed |
| `unit` | Unit in which the part is sold | ml_text | - | - | - |
| `purchase_price_price_unit_currency` | Numeric measure for purchase price/price unit Currency | decimal | - | ×2 | - |
| `purchase_price_packaging_currency` | Numeric measure for purchase price/packaging Currency | decimal | - | ×2 | - |
| `include_supplemental_parts_parts_list_manufacturing_data` | Whole-number setting for include supplemental parts (parts list / manufacturing data) | integer | - | - | - |
| `include_supplemental_parts_parts_list` | Whole-number setting for include supplemental parts (parts list) | integer | - | - | - |
| `include_supplemental_parts_summarized_parts_list` | Whole-number setting for include supplemental parts (summarized parts list / manufacturing data) | integer | - | - | - |
| `include_supplemental_parts_summarized_parts_list_2` | Whole-number setting for include supplemental parts (summarized parts list) | integer | - | - | - |
| `replacement_part_description` | Description within replacement part | ml_text | - | - | - |
| `replacement_part_date` | Date within replacement part | datetime | - | - | - |
| `replacement_part_number` | Number within replacement part | text | - | - | - |
| `replacement_part_original_part` | Original part within replacement part | ml_text | - | - | - |
| `spare_part` | Free-form entry for spare part | text | - | - | - |
| `external_document` | Free-form entry for external document | text | - | ×20 | - |
| `family` | Product family or series | text | - | - | - |
| `fax` | Fax number | text | - | - | - |
| `total_weight_part` | Value with unit for total weight (part) | quantity | Mass | - | - |
| `trade_electrical_engineering` | Yes/no indicator: trade 'Electrical engineering' | boolean | - | - | - |
| `trade_fluid_power_undefined` | Yes/no indicator: trade 'Fluid power (undefined)' | boolean | - | - | - |
| `trade_fluid_power` | Yes/no indicator: trade 'Fluid power' | boolean | - | - | - |
| `trade_gas_engineering` | Yes/no indicator: trade 'Gas engineering' | boolean | - | - | - |
| `trade_hydraulics` | Yes/no indicator: trade 'Hydraulics' | boolean | - | - | - |
| `trade_cooling_lubricant` | Yes/no indicator: trade 'Cooling lubricant' | boolean | - | - | - |
| `trade_cooling` | Yes/no indicator: trade 'Cooling' | boolean | - | - | - |
| `trade_mechanics` | Yes/no indicator: trade 'Mechanics' | boolean | - | - | - |
| `trade_pneumatics` | Yes/no indicator: trade 'Pneumatics' | boolean | - | - | - |
| `trade_lubrication` | Yes/no indicator: trade 'Lubrication' | boolean | - | - | - |
| `trade_process_engineering` | Yes/no indicator: trade 'Process engineering' | boolean | - | - | - |
| `weight_part` | Value with unit for weight (part) | quantity | Mass | - | - |
| `weight_individual_packaging` | Value with unit for weight (individual packaging) | quantity | Mass | - | - |
| `weight_packaging` | Value with unit for weight (packaging) | quantity | Mass | - | - |
| `global_asset_id` | Free-form entry for global Asset ID | text | - | - | - |
| `group_number` | Free-form entry for group number | text | - | - | - |
| `manufacturer` | Maker or brand of the part | text | - | - | - |
| `break_up_in_parts_list` | Expand the assembly into its members in the parts list | integer | - | - | - |
| `break_up_in_parts_list_manufacturing_data` | Whole-number setting for break up in parts list (manufacturing data) | integer | - | - | - |
| `break_up_in_summarized_parts_list` | Whole-number setting for break up in summarized parts list | integer | - | - | - |
| `break_up_in_summarized_parts_list_manufacturing_data` | Whole-number setting for break up in summarized parts list (manufacturing data) | integer | - | - | - |
| `suppress_in_bill_of_materials` | Hide the part from bill-of-materials output | boolean | - | - | - |
| `identification` | Language-dependent wording for identification | ml_text | - | - | - |
| `classification_number` | Number within classification | text | - | - | - |
| `classification_version` | Version within classification | text | - | - | - |
| `customer_number` | Free-form entry for customer number | text | - | - | - |
| `short_name` | Free-form entry for short name | text | - | - | - |
| `storage_transport_and_packaging_requirement` | Language-dependent wording for storage, transport and packaging (requirement) | ml_text | - | - | - |
| `country` | Country of the address | text | - | - | - |
| `full_name` | Free-form entry for full name | text | - | - | - |
| `service_time` | Free-form entry for service time | text | - | - | - |
| `performance_description_item_device` | Language-dependent wording for performance description (item, device) | ml_text | - | - | - |
| `performance_description_standardized_description_device` | Description (device, utility, service) within performance description, standardized | ml_text | - | - | - |
| `performance_description_standardized_performance_group_item` | Performance group item number within performance description, standardized | ml_text | - | - | - |
| `performance_description_standardized_item_number_device` | Item number (device, utility, service) within performance description, standardized | ml_text | - | - | - |
| `performance_description_standardized_item_keyword_device` | Item keyword (device, utility, service) within performance description, standardized | ml_text | - | - | - |
| `performance_unit_bill_of_quantities` | Language-dependent wording for performance unit (bill of quantities) | ml_text | - | - | - |
| `bill_of_quantities_identifier` | Identifier within bill of quantities | integer | - | - | - |
| `supplier` | Vendor the part is normally bought from | text | - | - | - |
| `supplier_batch_number` | Language-dependent wording for supplier batch number | ml_text | - | - | - |
| `delivery_length` | Numeric measure for delivery length | decimal | - | - | - |
| `manual_control_devices` | Language-dependent wording for manual control devices | ml_text | - | - | - |
| `quantity_packaging` | Numeric measure for quantity/packaging | decimal | - | - | - |
| `quantity_unit` | Language-dependent wording for quantity unit | ml_text | - | - | - |
| `method` | Language-dependent wording for method | ml_text | - | - | - |
| `method_name` | Language-dependent wording for method name | ml_text | - | - | - |
| `name` | Name of the entry | text | - | - | - |
| `name_2` | Name of the entry | text | - | ×3 | - |
| `name_accessory_list` | Free-form entry for name (accessory list) | text | - | - | - |
| `name_accessory_placement` | Free-form entry for name (accessory placement) | text | - | - | - |
| `zip_code_p_o_box` | Free-form entry for zip code (P.O. box) | text | - | - | - |
| `zip_code_city` | Free-form entry for zip code (City) | text | - | - | - |
| `item_number_manufacturer` | Language-dependent wording for item number (manufacturer) | ml_text | - | - | - |
| `p_o_box` | Free-form entry for p.O. box | text | - | - | - |
| `price_unit` | Quantity to which the stated price applies | integer | - | - | - |
| `product_group` | Mid-level classification of the part | enum | - | - | - |
| `generic_product_group` | Top-level discipline classification of the part | enum | - | - | - |
| `product_type` | Type designation given by the maker | ml_text | - | - | - |
| `product_subgroup` | Fine-grained classification below the product group | enum | - | - | - |
| `process_pressure_overpressure_max` | Upper bound of process pressure (overpressure) | quantity | Pressure | - | - |
| `discount` | Price reduction granted on the part | decimal | - | - | - |
| `busbars_part_number` | Part number within busbars | text | - | - | - |
| `busbars_part_variant` | Part variant within busbars | text | - | - | - |
| `busbar_support_part_number` | Part number within busbar support | text | - | - | - |
| `busbar_support_part_variant` | Part variant within busbar support | text | - | - | - |
| `lubrication_maintenance` | Free-form entry for lubrication / maintenance | text | - | - | - |
| `street` | Street of the address | text | - | - | - |
| `barcode_number` | Number encoded in the barcode on the packaging | text | - | - | - |
| `barcode_type` | Symbology of the barcode | text | - | - | - |
| `part_group` | Free-form entry for part group | text | - | - | - |
| `phone` | Telephone number | text | - | - | - |
| `type_number` | Free-form entry for type number | text | - | - | - |
| `sales_price_currency` | Numeric measure for sales price Currency | decimal | - | ×2 | - |
| `wearing_part` | Free-form entry for wearing part | text | - | - | - |
| `usage_for_labeling_type` | Language-dependent wording for usage for labeling type | ml_text | - | - | - |
| `maintenance_interval` | Language-dependent wording for maintenance interval | ml_text | - | - | - |
| `maintenance_cycle` | Language-dependent wording for maintenance cycle | ml_text | - | - | - |
| `city` | Town of the address | text | - | - | - |
| `accessory_code` | Free-form entry for accessory code | text | - | - | - |
| `insert_complete_accessory_list` | Yes/no indicator: insert complete accessory list | boolean | - | - | - |
| `user_defined_properties_identifying_name` | Internal name of a user-defined property | text | - | ×n | - |
| `user_defined_properties_value` | Content of a user-defined property | ml_text | - | ×n | - |
| `free_properties_displayed_name` | Caption of a free-form extra property | ml_text | - | ×n | - |
| `free_properties_unit` | Unit label of a free-form extra property | text | - | ×n | - |
| `free_properties_value` | Content of a free-form extra property | ml_text | - | ×n | - |
| `configurator` | Free-form entry for configurator | text | - | ×n | - |
| `subtrade_electrical_engineering` | Language-dependent wording for subtrade 'Electrical engineering' | ml_text | - | ×n | - |
| `subtrade_fluid_power_undefined` | Language-dependent wording for subtrade 'Fluid power (undefined)' | ml_text | - | ×n | - |
| `subtrade_gas_engineering` | Language-dependent wording for subtrade 'Gas engineering' | ml_text | - | ×n | - |
| `subtrade_hydraulics` | Language-dependent wording for subtrade 'Hydraulics' | ml_text | - | ×n | - |
| `subtrade_cooling_lubricant` | Language-dependent wording for subtrade 'Cooling lubricant' | ml_text | - | ×n | - |
| `subtrade_cooling` | Language-dependent wording for subtrade 'Cooling' | ml_text | - | ×n | - |
| `subtrade_mechanics` | Language-dependent wording for subtrade 'Mechanics' | ml_text | - | ×n | - |
| `subtrade_pneumatics` | Language-dependent wording for subtrade 'Pneumatics' | ml_text | - | ×n | - |
| `subtrade_lubrication` | Language-dependent wording for subtrade 'Lubrication' | ml_text | - | ×n | - |
| `subtrade_process_engineering` | Language-dependent wording for subtrade 'Process engineering' | ml_text | - | ×n | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-059 Part properties: Electrical ratings `[core]`
**Shall:** Seized Schematic shall provide the following properties (149 entries) on the exchange element `part` and `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `output_speed_max` | Upper bound of output speed | quantity | Rated speed | - | - |
| `output_speed_min` | Lower bound of output speed | quantity | Rated speed | - | - |
| `starting_current_max` | Upper bound of starting current | quantity | Amperage | - | - |
| `start_up_time` | Value with unit for start-up time | quantity | Time | - | - |
| `drive_torque` | Value with unit for drive torque | quantity | Work | - | - |
| `drive_torque_specified_max` | Upper bound of drive torque (specified) | quantity | Work | - | - |
| `drive_torque_specified_min` | Lower bound of drive torque (specified) | quantity | Work | - | - |
| `number_of_outputs` | Count of outputs | integer | - | - | - |
| `number_of_inputs` | Count of inputs | integer | - | - | - |
| `output_voltage` | Value with unit for output voltage | quantity | Voltage | - | - |
| `output_voltage_with_ac` | Value with unit for output voltage (with AC) | quantity | Voltage | - | - |
| `output_voltage_adjustable` | Value with unit for output voltage, adjustable | quantity | Voltage | - | - |
| `tripping_characteristic` | Free-form entry for tripping characteristic | text | - | - | - |
| `rated_breaking_capacity_ac` | Value with unit for rated breaking capacity (AC) | quantity | Amperage | - | - |
| `rated_breaking_capacity_dc` | Value with unit for rated breaking capacity (DC) | quantity | Amperage | - | - |
| `rated_ultimate_short_circuit_breaking_capacity_icu` | Value with unit for rated ultimate short-circuit breaking capacity (Icu) | quantity | Amperage | - | - |
| `rated_ultimate_short_circuit_making_capacity_icm` | Value with unit for rated ultimate short-circuit making capacity (Icm) | quantity | Amperage | - | - |
| `rated_apparent_power` | Value with unit for rated apparent power | quantity | Power | - | - |
| `rated_current_ln_for_power_dissipation_specification` | Value with unit for rated current (ln) for power dissipation specification | quantity | Amperage | - | - |
| `service_short_circuit_breaking_capacity_ics_as_pct_of_icu` | Value with unit for service short-circuit breaking capacity (Ics as % of Icu) | quantity | Percentage | - | - |
| `service_short_circuit_breaking_capacity_ics` | Value with unit for service short-circuit breaking capacity (Ics) | quantity | Amperage | - | - |
| `operating_voltage_ac_50_hz_max` | Upper bound of operating voltage (AC 50 Hz) | quantity | Voltage | - | - |
| `operating_voltage_ac_50_hz_min` | Lower bound of operating voltage (AC 50 Hz) | quantity | Voltage | - | - |
| `operating_voltage_ac_60_hz_max` | Upper bound of operating voltage (AC 60 Hz) | quantity | Voltage | - | - |
| `operating_voltage_ac_60_hz_min` | Lower bound of operating voltage (AC 60 Hz) | quantity | Voltage | - | - |
| `operating_voltage_dc_max` | Upper bound of operating voltage (DC) | quantity | Voltage | - | - |
| `operating_voltage_dc_min` | Lower bound of operating voltage (DC) | quantity | Voltage | - | - |
| `characteristic_of_backup_fuse` | Free-form entry for characteristic of backup fuse | text | - | - | - |
| `continuous_heating_power_at_10degc` | Value with unit for continuous heating power (at 10°C) | quantity | Power | - | - |
| `continuous_heating_power_at_20degc` | Value with unit for continuous heating power (at 20°C) | quantity | Power | - | - |
| `torque` | Value with unit for torque | quantity | Work | - | - |
| `torque_at_max_rotation_speed` | Value with unit for torque (at max. rotation speed) | quantity | Work | - | - |
| `torque_at_min_rotation_speed` | Value with unit for torque (at min. rotation speed) | quantity | Work | - | - |
| `torque_max` | Upper bound of torque | quantity | Work | - | - |
| `rotation_speed_max` | Upper bound of rotation speed | quantity | Frequency | - | - |
| `rotation_speed_min` | Lower bound of rotation speed | quantity | Frequency | - | - |
| `self_inductance` | Value with unit for self-inductance | quantity | Inductance | - | - |
| `self_capacitance` | Value with unit for self-capacitance | quantity | Electrical capacity | - | - |
| `input_voltage_ui_max` | Upper bound of input voltage (Ui) | quantity | Voltage | - | - |
| `input_current_li_max` | Upper bound of input current (Li) | quantity | Amperage | - | - |
| `duty_cycle` | Value with unit for duty cycle | quantity | Time | - | - |
| `inrush_current` | Value with unit for inrush current | quantity | Amperage | - | - |
| `inrush_current_max` | Upper bound of inrush current | quantity | Amperage | - | - |
| `inrush_current_min` | Lower bound of inrush current | quantity | Amperage | - | - |
| `remote_control_function` | Language-dependent wording for remote control function | ml_text | - | - | - |
| `frequency` | Value with unit for frequency | quantity | Frequency | - | - |
| `frequency_input_voltage` | Value with unit for frequency (input voltage) | quantity | Frequency | - | - |
| `frequency_range` | Value with unit for frequency range | quantity | Frequency | - | - |
| `frequency_range_max` | Upper bound of frequency range | quantity | Frequency | - | - |
| `frequency_range_min` | Lower bound of frequency range | quantity | Frequency | - | - |
| `impedance` | Value with unit for impedance | quantity | Electrical resistance | - | - |
| `inductance_la_max` | Upper bound of inductance (La) | quantity | Inductance | - | - |
| `inductance_per_length` | Value with unit for inductance per length | quantity | Inductance per length | - | - |
| `internal_inductance` | Value with unit for internal inductance | quantity | Inductance | - | - |
| `internal_inductance_li_max` | Upper bound of internal inductance (Li) | quantity | Inductance | - | - |
| `internal_inductance_max` | Upper bound of internal inductance | quantity | Inductance | - | - |
| `internal_capacitance` | Value with unit for internal capacitance | quantity | Electrical capacity | - | - |
| `internal_capacitance_ci_max` | Upper bound of internal capacitance (Ci) | quantity | Electrical capacity | - | - |
| `internal_capacitance_max` | Upper bound of internal capacitance | quantity | Electrical capacity | - | - |
| `insulation` | Whole-number setting for insulation | integer | - | - | - |
| `insulation_exists` | Yes/no indicator: insulation exists | boolean | - | - | - |
| `capacitive_load` | Value with unit for capacitive load | quantity | Electrical capacity | - | - |
| `capacitance` | Value with unit for capacitance | quantity | Electrical capacity | - | - |
| `capacitance_ca_max` | Upper bound of capacitance (Ca) | quantity | Electrical capacity | - | - |
| `power_consumption` | Value with unit for power consumption | quantity | Power | - | - |
| `power_consumption_max` | Upper bound of power consumption | quantity | Power | - | - |
| `power_requirement_max` | Upper bound of power requirement | quantity | Power | - | - |
| `power_requirement_min` | Lower bound of power requirement | quantity | Power | - | - |
| `power_factor_cos_phi` | Ratio of active to apparent power | decimal | - | - | - |
| `power_circuit_breaker_test_available` | Language-dependent wording for power circuit breaker - test available | ml_text | - | - | - |
| `power_control` | Language-dependent wording for power control | ml_text | - | - | - |
| `conductivity_at_20_degc` | Free-form entry for conductivity (at +20 °C) | text | - | - | - |
| `mass_moment_of_inertia_of_the_load` | Value with unit for mass moment of inertia of the load | quantity | Inertia moment | - | - |
| `motor_nominal_power` | Value with unit for motor nominal power | quantity | Power | - | - |
| `nominal_output_torque` | Rated value for output torque | quantity | Work | - | - |
| `nominal_drive_torque` | Rated value for drive torque | quantity | Work | - | - |
| `nominal_rotation_speed` | Rated value for rotation speed | quantity | Rated speed | - | - |
| `nominal_inductance` | Rated value for inductance | quantity | Electrical capacity | - | - |
| `nominal_power` | Rated value for power | quantity | Power | - | - |
| `nominal_power_in_kw_max` | Upper bound of nominal power (in kW) | quantity | Power | - | - |
| `nominal_power_in_kw_min` | Lower bound of nominal power (in kW) | quantity | Power | - | - |
| `nominal_power_consumption` | Rated value for power consumption | quantity | Power | - | - |
| `nominal_power_requirement` | Rated value for power requirement | quantity | Power | - | - |
| `nominal_voltage` | Rated value for voltage | quantity | Voltage | - | - |
| `nominal_voltage_load_circuit` | Rated value for voltage (load circuit) | quantity | Voltage | - | - |
| `nominal_voltage_control_circuit` | Rated value for voltage (control circuit) | quantity | Voltage | - | - |
| `nominal_voltage_ac_50_hz` | Rated value for voltage (AC 50 Hz) | quantity | Voltage | - | - |
| `nominal_voltage_ac` | Rated value for voltage (AC) | quantity | Voltage | - | - |
| `nominal_voltage_dc` | Rated value for voltage (DC) | quantity | Voltage | - | - |
| `nominal_current` | Rated value for current | quantity | Amperage | - | - |
| `nominal_current_max` | Upper bound of nominal current | quantity | Amperage | - | - |
| `nominal_current_min` | Lower bound of nominal current | quantity | Amperage | - | - |
| `nominal_current_consumption` | Rated value for current consumption | quantity | Amperage | - | - |
| `ohmic_resistance` | Value with unit for ohmic resistance | quantity | Electrical resistance | - | - |
| `number_of_poles` | Count of poles of the switching device | integer | - | - | - |
| `test_voltage` | Value with unit for test voltage | quantity | Voltage | - | - |
| `feedback_signal_available` | Language-dependent wording for feedback signal available | ml_text | - | - | - |
| `switching_frequency` | Value with unit for switching frequency | quantity | Rated speed | - | - |
| `switching_capacity` | Value with unit for switching capacity | quantity | Power | - | - |
| `switching_current_resistive_load` | Value with unit for switching current (resistive load) | quantity | Amperage | - | - |
| `circuit_type` | Language-dependent wording for circuit type | ml_text | - | - | - |
| `apparent_power` | Value with unit for apparent power | quantity | Power | - | - |
| `fuse_type_tripping_characteristic` | Tripping characteristic within fuse type | text | - | - | - |
| `voltage_load_resistive_load_dc_max` | Upper bound of voltage load (resistive load, DC) | quantity | Voltage | - | - |
| `specific_heat_output` | Value with unit for specific heat output | quantity | Thermal conductivity | - | - |
| `control_signal_type` | Type within control signal | ml_text | - | - | - |
| `shock_load` | Value with unit for shock load | quantity | Amperage | - | - |
| `current_consumption` | Value with unit for current consumption | quantity | Amperage | - | - |
| `current_consumption_max` | Upper bound of current consumption | quantity | Amperage | - | - |
| `current_carrying_capacity` | Value with unit for current carrying capacity | quantity | Amperage | - | - |
| `current_carrying_capacity_resistive_load_dc_max` | Upper bound of current carrying capacity (resistive load, DC) | quantity | Amperage | - | - |
| `current_carrying_capacity_per_i_o_signal_max` | Upper bound of current carrying capacity (per I/O signal) | quantity | Amperage | - | - |
| `amperage_fuse_on_site` | Value with unit for amperage (fuse, on-site) | quantity | Amperage | - | - |
| `power_supply` | Value with unit for power supply | quantity | Voltage | - | - |
| `power_supply_type` | Type within power supply | quantity | Voltage | - | - |
| `power_supply_required_external` | Required (external) within power supply | boolean | - | - | - |
| `power_supply_available_internal` | Available (internal) within power supply | boolean | - | - | - |
| `travel_speed` | Value with unit for travel speed | quantity | Speed | - | - |
| `travel_speed_max` | Upper bound of travel speed | quantity | Speed | - | - |
| `power_dissipation_per_pole_current_dependent` | Value with unit for power dissipation (per pole), current-dependent | quantity | Power | - | - |
| `power_dissipation_static_current_independent` | Value with unit for power dissipation (static), current-independent | quantity | Power | - | - |
| `active_power_loss` | Value with unit for active power loss | quantity | Power | - | - |
| `supply_voltage` | Value with unit for supply voltage | quantity | Voltage | - | - |
| `supply_voltage_ac_50_hz` | Value with unit for supply voltage (AC 50 Hz) | quantity | Voltage | - | - |
| `supply_voltage_ac_50_hz_max` | Upper bound of supply voltage (AC 50 Hz) | quantity | Voltage | - | - |
| `supply_voltage_ac_50_hz_min` | Lower bound of supply voltage (AC 50 Hz) | quantity | Voltage | - | - |
| `supply_voltage_ac_60_hz` | Value with unit for supply voltage (AC 60 Hz) | quantity | Voltage | - | - |
| `supply_voltage_ac_60_hz_max` | Upper bound of supply voltage (AC 60 Hz) | quantity | Voltage | - | - |
| `supply_voltage_ac_60_hz_min` | Lower bound of supply voltage (AC 60 Hz) | quantity | Voltage | - | - |
| `supply_voltage_dc` | Value with unit for supply voltage (DC) | quantity | Voltage | - | - |
| `supply_voltage_dc_max` | Upper bound of supply voltage (DC) | quantity | Voltage | - | - |
| `supply_voltage_dc_min` | Lower bound of supply voltage (DC) | quantity | Voltage | - | - |
| `supply_voltage_adjustable` | Value with unit for supply voltage adjustable | quantity | Voltage | - | - |
| `supply_voltage_max` | Upper bound of supply voltage | quantity | Voltage | - | - |
| `supply_voltage_min` | Lower bound of supply voltage | quantity | Voltage | - | - |
| `supply_voltage_range` | Value with unit for supply voltage range | quantity | Voltage | - | - |
| `active_power` | Value with unit for active power | quantity | Power | - | - |
| `active_power_general_power_supply_max` | Upper bound of active power (general power supply) | quantity | Power | - | - |
| `active_power_uninterruptible_power_supply_max` | Upper bound of active power (uninterruptible power supply) | quantity | Power | - | - |
| `efficiency` | Ratio of useful output to input energy | quantity | Percentage | - | - |
| `external_inductance_lo_max` | Upper bound of external inductance (Lo) | quantity | Inductance | - | - |
| `external_inductance_max` | Upper bound of external inductance | quantity | Inductance | - | - |
| `external_capacitance_co_max` | Upper bound of external capacitance (Co) | quantity | Electrical capacity | - | - |
| `external_capacitance_max` | Upper bound of external capacitance | quantity | Electrical capacity | - | - |
| `overload_capability_overcurrent` | Overcurrent within overload capability | quantity | Amperage | - | - |
| `overcurrent_protection_device_fuse` | Value with unit for overcurrent protection device (fuse) | quantity | Amperage | - | - |
| `overcurrent_protection_device_fuse_max` | Upper bound of overcurrent protection device (fuse) | quantity | Amperage | - | - |
| `overcurrent_protection_device_fuse_stub_wiring_max` | Upper bound of overcurrent protection device (fuse, stub wiring) | quantity | Amperage | - | - |
| `overcurrent_protection_device_fuse_v_wiring_max` | Upper bound of overcurrent protection device (fuse, V wiring) | quantity | Amperage | - | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-060 Part properties: Dimensions, mounting and material data `[core]`
**Shall:** Seized Schematic shall provide the following properties (89 entries) on the exchange element `part` and `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `distance_base` | Numeric measure for distance base | decimal | - | - | - |
| `distance_cover` | Numeric measure for distance cover | decimal | - | - | - |
| `distance_rear_panel` | Numeric measure for distance rear panel | decimal | - | - | - |
| `distance_side_panel` | Numeric measure for distance side panel | decimal | - | - | - |
| `adjoining_distance` | Numeric measure for adjoining distance | decimal | - | - | - |
| `distance_of_the_pinch_point` | Numeric measure for distance of the pinch point | decimal | - | - | - |
| `mounting_type` | Whole-number setting for mounting type | integer | - | - | - |
| `clip_on_height` | Numeric measure for clip-on height | decimal | - | - | - |
| `alignable` | Yes/no indicator: alignable | boolean | - | - | - |
| `type_of_surface` | Kind or variant of surface | integer | - | - | - |
| `design_temperature` | Value with unit for design temperature | quantity | Temperature | - | - |
| `type_of_construction_housing` | Kind or variant of construction: Housing | ml_text | - | - | - |
| `operating_temperature` | Value with unit for operating temperature | quantity | Temperature | - | - |
| `operating_temperature_max` | Upper bound of operating temperature | quantity | Temperature | - | - |
| `operating_temperature_min` | Lower bound of operating temperature | quantity | Temperature | - | - |
| `width` | Outer width of the part | decimal | - | - | - |
| `profile_vertical_width` | Width within profile vertical | decimal | - | - | - |
| `width_top` | Numeric measure for width top | decimal | - | - | - |
| `width_bottom` | Numeric measure for width bottom | decimal | - | - | - |
| `maximum_bundle_diameter` | Numeric measure for maximum bundle diameter | decimal | - | - | - |
| `minimum_bundle_diameter` | Numeric measure for minimum bundle diameter | decimal | - | - | - |
| `material_thickness` | Value with unit for material thickness | quantity | Length | - | - |
| `mounting_clearance_width_left` | Left within mounting clearance Width | decimal | - | - | - |
| `mounting_clearance_width_right` | Right within mounting clearance Width | decimal | - | - | - |
| `mounting_clearance_height_above` | Above within mounting clearance Height | decimal | - | - | - |
| `mounting_clearance_height_below` | Below within mounting clearance Height | decimal | - | - | - |
| `mounting_clearance_depth_rear` | Rear within mounting clearance Depth | decimal | - | - | - |
| `mounting_clearance_depth_front` | Front within mounting clearance Depth | decimal | - | - | - |
| `mounting_position` | Language-dependent wording for mounting position | ml_text | - | - | - |
| `mounting_length` | Value with unit for mounting length | quantity | Length | - | - |
| `mounting_length_protective_tube` | Protective tube within mounting length | quantity | Length | - | - |
| `mounting_depth` | Numeric measure for mounting depth | decimal | - | - | - |
| `weight` | Mass of one unit of the part | decimal | - | - | - |
| `weight_in_kg_1000_m` | Value with unit for weight (in kg/1000 m) | quantity | Mass | - | - |
| `height` | Outer height of the part | decimal | - | - | - |
| `profile_horizontal_height` | Height within profile horizontal | decimal | - | - | - |
| `climate_class` | Language-dependent wording for climate class | ml_text | - | - | - |
| `length_max` | Upper bound of length | quantity | Length | - | - |
| `length_min` | Lower bound of length | quantity | Length | - | - |
| `mass` | Value with unit for mass | quantity | Mass | - | - |
| `center_mismatch` | Numeric measure for center mismatch | decimal | - | - | - |
| `mounting_surface` | Choice from a fixed list for mounting surface | enum | - | - | - |
| `surface_coating` | Language-dependent wording for surface coating | ml_text | - | - | - |
| `space_requirement` | Numeric measure for space requirement | decimal | - | - | - |
| `busbars_rail_spacing` | Rail spacing within busbars | decimal | - | - | - |
| `busbars_distance_between_rails_and_mounting_panel` | Distance between rails and mounting panel within busbars | decimal | - | - | - |
| `busbars_number_of_rails` | Number of rails within busbars | integer | - | - | - |
| `busbar_support_vertical_offset` | Vertical offset within busbar support | decimal | - | - | - |
| `rail_material` | Whole-number setting for rail material | integer | - | - | - |
| `slot_width` | Numeric measure for slot width | decimal | - | - | - |
| `finger_width` | Numeric measure for finger width | decimal | - | - | - |
| `subset_length` | Value with unit for subset / length | quantity | any | - | - |
| `temperature_max` | Upper bound of temperature | quantity | Temperature | - | - |
| `temperature_min` | Lower bound of temperature | quantity | Temperature | - | - |
| `temperature_coefficient` | Free-form entry for temperature coefficient | text | - | - | - |
| `depth` | Outer depth of the part | decimal | - | - | - |
| `base_depth` | Depth within base | decimal | - | - | - |
| `cover_depth` | Depth within cover | decimal | - | - | - |
| `profile_horizontal_depth` | Depth within profile horizontal | decimal | - | - | - |
| `profile_vertical_depth` | Depth within profile vertical | decimal | - | - | - |
| `rear_panel_depth` | Depth within rear panel | decimal | - | - | - |
| `side_panel_depth` | Depth within side panel | decimal | - | - | - |
| `door_hinge` | Hinge within door | enum | - | - | - |
| `door_type` | Type within door | text | - | - | - |
| `door_wall_thickness` | Wall thickness within door | decimal | - | - | - |
| `door_fold` | Numeric measure for door fold | decimal | - | - | - |
| `ambient_temperature_during_operation_max` | Upper bound of ambient temperature (during operation) | quantity | Temperature | - | - |
| `ambient_temperature_during_operation_min` | Lower bound of ambient temperature (during operation) | quantity | Temperature | - | - |
| `wall_thickness` | Numeric measure for wall thickness | decimal | - | - | - |
| `material_selection_list` | Whole-number setting for material selection list | integer | - | - | - |
| `permissible_surface_temperature_with_open_not_stationary` | Upper bound of permissible surface temperature (with open - not stationary - lines) | quantity | Temperature | - | - |
| `permissible_surface_temperature_with_stationary_lines_max` | Upper bound of permissible surface temperature (with stationary lines) | quantity | Temperature | - | - |
| `additional_length_default` | Numeric measure for additional length (default) | decimal | - | - | - |
| `overhang_base_back` | Base back within overhang | decimal | - | - | - |
| `overhang_base_left` | Base left within overhang | decimal | - | - | - |
| `overhang_base_right` | Base right within overhang | decimal | - | - | - |
| `overhang_base_front` | Base front within overhang | decimal | - | - | - |
| `overhang_cover_back` | Cover back within overhang | decimal | - | - | - |
| `overhang_cover_left` | Cover left within overhang | decimal | - | - | - |
| `overhang_cover_right` | Cover right within overhang | decimal | - | - | - |
| `overhang_cover_front` | Cover front within overhang | decimal | - | - | - |
| `overhang_rear_panel_left` | Rear panel left within overhang | decimal | - | - | - |
| `overhang_rear_panel_top` | Rear panel top within overhang | decimal | - | - | - |
| `overhang_rear_panel_right` | Rear panel right within overhang | decimal | - | - | - |
| `overhang_rear_panel_bottom` | Rear panel bottom within overhang | decimal | - | - | - |
| `overhang_side_panel_back` | Side panel back within overhang | decimal | - | - | - |
| `overhang_side_panel_top` | Side panel top within overhang | decimal | - | - | - |
| `overhang_side_panel_bottom` | Side panel bottom within overhang | decimal | - | - | - |
| `overhang_side_panel_front` | Side panel front within overhang | decimal | - | - | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-061 Part properties: Connection and cable data `[core]`
**Shall:** Seized Schematic shall provide the following properties (87 entries) on the exchange element `part` and `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `jacket_cable_stripping_length` | Value with unit for jacket (cable) stripping length | quantity | Length | - | - |
| `disconnection_characteristic` | Free-form entry for disconnection characteristic | text | - | - | - |
| `conductor_end_sleeve_suitable_for_short_circuit_proof` | Suitable for short-circuit proof conductors within conductor end sleeve | boolean | - | - | - |
| `conductor_end_sleeve_total_length` | Total length within conductor end sleeve | quantity | any | - | - |
| `conductor_end_sleeve_sleeve_length` | Sleeve length within conductor end sleeve | quantity | Length | - | - |
| `conductor_end_sleeve_flag_marker_exists` | Flag marker exists within conductor end sleeve | boolean | - | - | - |
| `connectable_cable_type` | Language-dependent wording for connectable cable type | ml_text | - | - | - |
| `connection_point_type` | Language-dependent wording for connection point type | ml_text | - | - | - |
| `connection_category_default` | Choice from a fixed list for connection category (default) | enum | - | - | - |
| `connecting_cable_application_area` | Application area within connecting cable | ml_text | - | - | - |
| `connecting_cable_color` | Color within connecting cable | ml_text | - | - | - |
| `connecting_cable_length` | Length within connecting cable | quantity | Length | - | - |
| `connection_cable_cross_section` | Cross-section within connection cable | quantity | Area | - | - |
| `connection_dimension_default` | Value with unit for connection dimension (default) | quantity | any | - | - |
| `number_of_process_connections_points` | Count of process connections points | integer | - | - | - |
| `number_of_ipcf_compatible_wireless_modules` | Count of iPCF compatible wireless modules | quantity | Quantity | - | - |
| `tightening_torque` | Value with unit for tightening torque | quantity | Work | - | - |
| `tightening_torque_max` | Upper bound of tightening torque | quantity | Work | - | - |
| `tightening_torque_min` | Lower bound of tightening torque | quantity | Work | - | - |
| `designed_as_outdoor_cable` | Language-dependent wording for designed as outdoor cable | ml_text | - | - | - |
| `provision_of_cable_gland` | Language-dependent wording for provision of cable gland | ml_text | - | - | - |
| `provision_of_cable` | Language-dependent wording for provision of cable | ml_text | - | - | - |
| `load_capacity_of_the_cable` | Value with unit for load capacity of the cable | quantity | Amperage | - | - |
| `bolt_thread_dimension_metric` | Whole-number setting for bolt thread dimension (metric) | integer | - | - | - |
| `crimp_contact_contact_type` | Contact type within crimp contact | integer | - | - | - |
| `crimp_contact_diameter_plug` | Diameter (plug) within crimp contact | quantity | any | - | - |
| `crimp_contact_contact_version` | Contact version within crimp contact | integer | - | - | - |
| `diameter_cable_entry` | Cable entry within diameter | quantity | Area | - | - |
| `operating_area_cable` | Cable within operating area | ml_text | - | - | - |
| `recommended_cable_diameter` | Value with unit for recommended cable diameter | quantity | Area | - | - |
| `suitable_for_cable_diameter` | Usability with cable diameter | ml_text | - | - | - |
| `thread_size_metric` | Value with unit for thread size (metric) | quantity | Length | - | - |
| `thread_dimension` | Value with unit for thread dimension | quantity | Length | - | - |
| `thread_dimension_fitting` | Value with unit for thread dimension (fitting) | quantity | Length | - | - |
| `cables_included` | Language-dependent wording for cables included | ml_text | - | - | - |
| `cable_cross_section` | Cross-section within cable | quantity | Area | - | - |
| `cable_drag_chain_suitable` | Drag-chain suitable within cable | boolean | - | - | - |
| `cable_drag_chain_suitability_of_the_fixed_cable_version` | Drag-chain suitability of the fixed cable version within cable | boolean | - | - | - |
| `cable_voltage_level` | Voltage level within cable | ml_text | - | - | - |
| `cable_torsion_protected` | Torsion-protected within cable | boolean | - | - | - |
| `cable_torsional_shear_stress` | Torsional shear stress within cable | quantity | Pressure | - | - |
| `cable_torsion_resistant` | Torsion-resistant within cable | boolean | - | - | - |
| `cable_torsion_angle` | Torsion angle within cable | quantity | Angle | - | - |
| `cable_reel` | Language-dependent wording for cable reel | ml_text | - | - | - |
| `cable_reel_available` | Language-dependent wording for cable reel available | ml_text | - | - | - |
| `cable_outer_diameter` | Value with unit for cable outer diameter | quantity | Area | - | - |
| `cable_outer_diameter_max` | Upper bound of cable outer diameter | quantity | Area | - | - |
| `cable_outer_diameter_min` | Lower bound of cable outer diameter | quantity | Area | - | - |
| `cable_data` | Language-dependent wording for cable data | ml_text | - | - | - |
| `cable_entry_available` | Language-dependent wording for cable entry available | ml_text | - | - | - |
| `cable_diameter` | Value with unit for cable diameter | quantity | Area | - | - |
| `cable_entry_into_device` | Language-dependent wording for cable entry into device | ml_text | - | - | - |
| `cable_length_max` | Upper bound of cable length | quantity | Length | - | - |
| `cable_length_routed` | Value with unit for cable length, routed | quantity | Length | - | - |
| `cable_jacket_color` | Color within cable jacket | ml_text | - | - | - |
| `terminal_color` | Color within terminal | ml_text | - | - | - |
| `terminal_potential` | Value with unit for terminal potential | quantity | Voltage | - | - |
| `contact_potential` | Value with unit for contact potential | quantity | Voltage | - | - |
| `conductor_design_cable` | Language-dependent wording for conductor design (cable) | ml_text | - | - | - |
| `conductor_class` | Whole-number setting for conductor class | integer | - | - | - |
| `conductor_cross_section` | Value with unit for conductor cross-section | quantity | Area | - | - |
| `conductor_cross_section_awg` | Free-form entry for conductor cross-section AWG | text | - | - | - |
| `conductor_cross_section_awg_max` | Upper bound of conductor cross-section AWG | text | - | - | - |
| `conductor_cross_section_awg_min` | Lower bound of conductor cross-section AWG | text | - | - | - |
| `conductor_cross_section_max` | Upper bound of conductor cross-section | quantity | Area | - | - |
| `conductor_cross_section_min` | Lower bound of conductor cross-section | quantity | Area | - | - |
| `measuring_transducer_line_connection_cable_pipe` | Line connection (cable / pipe) within measuring transducer | ml_text | - | - | - |
| `nominal_size_connection_size` | Rated value for size / connection size | quantity | any | - | - |
| `cross_section` | Value with unit for cross-section | quantity | Area | - | - |
| `cross_section_max` | Upper bound of cross-section | quantity | Area | - | - |
| `feedback_contact_available` | Language-dependent wording for feedback contact available | ml_text | - | - | - |
| `rail_cross_section` | Numeric measure for rail cross-section | decimal | - | - | - |
| `plug_type` | Language-dependent wording for plug type | ml_text | - | - | - |
| `plug_in_connector_connection` | Language-dependent wording for plug-in connector (connection) | ml_text | - | ×2 | - |
| `plug_in_connector_design` | Language-dependent wording for plug-in connector design | ml_text | - | - | - |
| `plug_in_connector_housing_connection` | Language-dependent wording for plug-in connector housing (connection) | ml_text | - | ×2 | - |
| `current_carrying_capacity_per_connection_socket_max` | Upper bound of current carrying capacity (per connection socket) | quantity | Amperage | - | - |
| `torsional_load` | Value with unit for torsional load | quantity | Angle | - | - |
| `torsional_speed` | Value with unit for torsional speed | quantity | Rated speed | - | - |
| `torsion_cycles_number` | Number within torsion cycles | integer | - | - | - |
| `material_of_the_inner_conductor` | Language-dependent wording for material of the inner conductor | ml_text | - | - | - |
| `material_of_the_cable_jacket` | Language-dependent wording for material of the cable jacket | ml_text | - | - | - |
| `permissible_cable_outer_temperature_fixed_installation_max` | Upper bound of permissible cable outer temperature (fixed installation) | quantity | Temperature | - | - |
| `permissible_cable_outer_temperature_when_moving_max` | Upper bound of permissible cable outer temperature (when moving) | quantity | Temperature | - | - |
| `permitted_bending_radius_moving_application_free_movement` | Lower bound of permitted bending radius (moving application / free movement) | quantity | Length | - | - |
| `permitted_bending_radius_moving_application_with_forced` | Lower bound of permitted bending radius (moving application with forced guidance) | quantity | Length | - | - |
| `permitted_bending_radius_stationary_application_permanent` | Lower bound of permitted bending radius (stationary application / permanent installation) | quantity | Length | - | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-062 Part properties: Fluid, process and measuring data `[core]`
**Shall:** Seized Schematic shall provide the following properties (146 entries) on the exchange element `part` and `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `sealing` | Language-dependent wording for sealing | ml_text | - | - | - |
| `intake_pressure` | Value with unit for intake pressure | quantity | Pressure | - | - |
| `intake_pressure_max` | Upper bound of intake pressure | quantity | Pressure | - | - |
| `intake_pressure_min` | Lower bound of intake pressure | quantity | Pressure | - | - |
| `intake_temperature` | Value with unit for intake temperature | quantity | Temperature | - | - |
| `intake_capacity` | Value with unit for intake capacity | quantity | Flow rate | - | - |
| `intake_volume` | Value with unit for intake volume | quantity | Flow rate | - | - |
| `intake_flow_rate_max` | Upper bound of intake flow rate | quantity | Flow rate | - | - |
| `intake_flow_rate_min` | Lower bound of intake flow rate | quantity | Flow rate | - | - |
| `number_of_auxiliary_powers_specifically_pneumatic` | Count of auxiliary powers (specifically pneumatic) | integer | - | - | - |
| `number_of_pneumatic_ports` | Count of pneumatic ports | integer | - | - | - |
| `number_of_pneumatic_ports_outputs` | Count of pneumatic ports (outputs) | integer | - | - | - |
| `number_of_pneumatic_ports_inputs` | Count of pneumatic ports (inputs) | integer | - | - | - |
| `number_of_pneumatic_ports_exhaust` | Count of pneumatic ports (exhaust) | integer | - | - | - |
| `number_of_pneumatic_ports_control_ports` | Count of pneumatic ports (control ports) | integer | - | - | - |
| `type_of_sealing` | Kind or variant of sealing | ml_text | - | - | - |
| `type_of_seal_ex` | Kind or variant of seal (EX) | ml_text | - | - | - |
| `type_of_heating_cooling` | Kind or variant of heating / cooling | ml_text | - | - | - |
| `type_of_cooling` | Kind or variant of cooling | ml_text | - | - | - |
| `type_of_flow` | Kind or variant of flow | quantity | Flow rate | - | - |
| `type_of_cooling_medium` | Kind or variant of cooling medium | ml_text | - | - | - |
| `type_of_sensor` | Kind or variant of sensor | ml_text | - | - | - |
| `retention_volume` | Value with unit for retention volume | quantity | Volume | - | - |
| `reception_volume` | Value with unit for reception volume | quantity | Volume | - | - |
| `type_of_construction_dynamic_seal` | Kind or variant of construction: Dynamic seal | ml_text | - | - | - |
| `type_of_construction_measuring_transducer` | Kind or variant of construction: Measuring transducer | ml_text | - | - | - |
| `type_of_construction_sensor` | Kind or variant of construction: Sensor | ml_text | - | - | - |
| `type_of_construction_static_seal` | Kind or variant of construction: Static seal | ml_text | - | - | - |
| `actual_volume_flow_accuracy` | Accuracy within actual volume flow | quantity | Flow rate | - | - |
| `density` | Value with unit for density | quantity | Mass per volume | - | - |
| `pressure_range` | Value with unit for pressure range | quantity | any | - | - |
| `pressure_area_dimension` | Dimension within pressure area | quantity | Area | - | - |
| `pressure_level` | Value with unit for pressure level | quantity | Pressure | - | - |
| `pressure_level_of_secondary_housing` | Value with unit for pressure level of secondary housing | quantity | Pressure | - | - |
| `flow_rate_operating_standard_volume_flow` | Value with unit for flow rate (operating / standard volume flow) | quantity | Flow rate | - | - |
| `flow_rate` | Value with unit for flow rate | quantity | Flow rate | - | - |
| `flow_direction_operating_flow_direction` | Operating flow direction within flow direction | ml_text | - | - | - |
| `dynamic_viscosity_accuracy` | Accuracy within dynamic viscosity | quantity | Dynamic viscosity | - | - |
| `dynamic_viscosity_range_start_value` | Start value within dynamic viscosity range | quantity | Dynamic viscosity | - | - |
| `dynamic_viscosity_range_end_value` | End value within dynamic viscosity range | quantity | Dynamic viscosity | - | - |
| `inlet_flow_rate` | Value with unit for inlet flow rate | quantity | Flow rate | - | - |
| `final_pressure_max` | Upper bound of final pressure | quantity | Pressure | - | - |
| `final_pressure_min` | Lower bound of final pressure | quantity | Pressure | - | - |
| `final_pressure_preset` | Value with unit for final pressure, preset | quantity | Pressure | - | - |
| `volume_capacity` | Value with unit for volume capacity | quantity | Volume | - | - |
| `grade_of_filtration` | Value with unit for grade of filtration | quantity | Length | - | - |
| `frequency_signal_processing` | Value with unit for frequency (signal processing) | quantity | Frequency | - | - |
| `frequency_signal_processing_set` | Value with unit for frequency (signal processing), set | quantity | Frequency | - | - |
| `function_in_rest_position` | Language-dependent wording for function in rest position | ml_text | - | - | - |
| `transport_capacity` | Value with unit for transport capacity | quantity | Flow rate | - | - |
| `transport_capacity_of_the_operating_fluid` | Value with unit for transport capacity of the operating fluid | quantity | Flow rate | - | - |
| `transport_volume` | Value with unit for transport volume | quantity | Flow rate | - | - |
| `fill_capacity` | Value with unit for fill capacity | quantity | Volume | - | - |
| `fill_volume` | Value with unit for fill volume | quantity | Volume | - | - |
| `blower_available` | Yes/no indicator: blower available | boolean | - | - | - |
| `blower_air_flow` | Value with unit for blower air flow | quantity | Flow rate | - | - |
| `total_pressure_difference_max` | Upper bound of total pressure difference | quantity | Pressure | - | - |
| `total_pressure_difference_min` | Lower bound of total pressure difference | quantity | Pressure | - | - |
| `total_cooling_capacity_at_35_35degc` | Value with unit for total cooling capacity (at 35/35°C) | quantity | Power | - | - |
| `total_flow_rate` | Value with unit for total flow rate | quantity | Flow rate | - | - |
| `hydraulic_power` | Value with unit for hydraulic power | quantity | Power | - | - |
| `hydraulic_efficiency` | Value with unit for hydraulic efficiency | quantity | Percentage | - | - |
| `actual_total_flow_rate` | Value with unit for actual total flow rate | quantity | Flow rate | - | - |
| `actual_total_flow_rate_max` | Upper bound of actual total flow rate | quantity | Flow rate | - | - |
| `actual_total_flow_rate_min` | Lower bound of actual total flow rate | quantity | Flow rate | - | - |
| `actual_power_hydraulic` | Value with unit for actual power (hydraulic) | quantity | Power | - | - |
| `actual_power_hydraulic_max` | Upper bound of actual power (hydraulic) | quantity | Power | - | - |
| `actual_power_hydraulic_min` | Lower bound of actual power (hydraulic) | quantity | Power | - | - |
| `actual_power_pneumatic` | Value with unit for actual power (pneumatic) | quantity | Power | - | - |
| `actual_power_pneumatic_max` | Upper bound of actual power (pneumatic) | quantity | Power | - | - |
| `actual_power_pneumatic_min` | Lower bound of actual power (pneumatic) | quantity | Power | - | - |
| `mass_flow` | Value with unit for mass flow | quantity | Mass flow | - | - |
| `measuring_range` | Value with unit for measuring range | quantity | any | - | - |
| `measuring_range_scale_length` | Value with unit for measuring range / scale length | quantity | any | - | - |
| `measuring_range_max` | Upper bound of measuring range | quantity | Percentage | - | - |
| `measuring_range_min` | Lower bound of measuring range | quantity | Percentage | - | - |
| `measuring_range_actual_volume_flow` | Measuring span covering actual volume flow | quantity | Flow rate | - | - |
| `measuring_range_density` | Measuring span covering density | quantity | Mass per volume | - | - |
| `measuring_range_pressure` | Measuring span covering pressure | quantity | Pressure | - | - |
| `measuring_range_dynamic_viscosity` | Measuring span covering dynamic viscosity | quantity | Dynamic viscosity | - | - |
| `measuring_range_humidity_in_pctr_h` | Measuring span covering humidity (in %r.H.) | quantity | Relative humidity | - | - |
| `measuring_range_weight` | Measuring span covering weight | quantity | Mass | - | - |
| `measuring_range_concentration_measurement` | Measuring span covering concentration measurement | quantity | Percentage | - | - |
| `measuring_range_mass_flow` | Measuring span covering mass flow | quantity | Standard flow rate | - | - |
| `measuring_range_quantity` | Measuring span covering quantity | quantity | any | - | - |
| `measuring_range_level` | Measuring span covering level | quantity | any | - | - |
| `measuring_range_normalized_volume_flow` | Measuring span covering normalized volume flow | quantity | Flow rate | - | - |
| `measuring_range_upper_limit` | Measuring span covering upper limit | quantity | Percentage | - | - |
| `measuring_range_switching_distance` | Measuring span covering switching distance | quantity | Length | - | - |
| `measuring_range_temperature` | Measuring span covering temperature | quantity | Temperature | - | - |
| `measuring_range_lower_limit` | Measuring span covering lower limit | quantity | Percentage | - | - |
| `measuring_range_ratio_measurement` | Measuring span covering ratio measurement | quantity | Percentage | - | - |
| `measuring_range_volume_measurement` | Measuring span covering volume measurement | quantity | Flow rate | - | - |
| `measurement_accuracy` | Language-dependent wording for measurement accuracy | ml_text | - | - | - |
| `measurand` | Language-dependent wording for measurand | ml_text | - | - | - |
| `nominal_total_flow_rate` | Rated value for total flow rate | quantity | Flow rate | - | - |
| `nominal_intake_pressure` | Rated value for intake pressure | quantity | Pressure | - | - |
| `nominal_pressure` | Rated value for pressure | quantity | Pressure | - | - |
| `nominal_pressure_series` | Rated value for pressure series | quantity | any | - | - |
| `nominal_power_hydraulic` | Rated value for power (hydraulic) | quantity | Power | - | - |
| `nominal_power_pneumatic` | Rated value for power (pneumatic) | quantity | Power | - | - |
| `nominal_flow_rate` | Rated value for flow rate | quantity | Flow rate | - | - |
| `nominal_flow_rate_intake_side` | Rated value for flow rate (intake side) | quantity | Flow rate | - | - |
| `nominal_flow_rate_compressed_air` | Rated value for flow rate (compressed air) | quantity | Flow rate | - | - |
| `nominal_size_diameter` | Rated value for size / diameter | quantity | Length | - | - |
| `emergency_control_function` | Language-dependent wording for emergency control function | ml_text | - | - | - |
| `emergency_control_function_closed` | Language-dependent wording for emergency control function (closed) | ml_text | - | - | - |
| `emergency_control_function_open` | Language-dependent wording for emergency control function (open) | ml_text | - | - | - |
| `nominal_cooling_capacity_l35w10_200_l_h` | Rated value for cooling capacity (L35W10 200 l/h) | quantity | Power | - | - |
| `nominal_cooling_capacity_l35w10_400_l_h` | Rated value for cooling capacity (L35W10 400 l/h) | quantity | Power | - | - |
| `pneumatically_operated` | Language-dependent wording for pneumatically operated | ml_text | - | - | - |
| `process_pressure_absolute_pressure_max` | Upper bound of process pressure (absolute pressure) | quantity | Pressure | - | - |
| `control_characteristic` | Whole-number setting for control characteristic | integer | - | - | - |
| `purity_class_of_the_pressurized_fluid` | Language-dependent wording for purity class of the pressurized fluid | ml_text | - | - | - |
| `purity_class_of_the_control_oil` | Language-dependent wording for purity class of the control oil | ml_text | - | - | - |
| `directional_characteristic` | Free-form entry for directional characteristic | text | - | - | - |
| `closing_pressure` | Value with unit for closing pressure | quantity | Pressure | - | - |
| `target_total_flow_rate` | Value with unit for target total flow rate | quantity | Flow rate | - | - |
| `target_total_flow_rate_max` | Upper bound of target total flow rate | quantity | Flow rate | - | - |
| `target_total_flow_rate_min` | Lower bound of target total flow rate | quantity | Flow rate | - | - |
| `target_power_hydraulic` | Value with unit for target power (hydraulic) | quantity | Power | - | - |
| `target_power_hydraulic_max` | Upper bound of target power (hydraulic) | quantity | Power | - | - |
| `target_power_hydraulic_min` | Lower bound of target power (hydraulic) | quantity | Power | - | - |
| `target_power_pneumatic` | Value with unit for target power (pneumatic) | quantity | Power | - | - |
| `target_power_pneumatic_max` | Upper bound of target power (pneumatic) | quantity | Power | - | - |
| `target_power_pneumatic_min` | Lower bound of target power (pneumatic) | quantity | Power | - | - |
| `setpoint` | Value with unit for setpoint | quantity | any | - | - |
| `pilot_pressure_max` | Upper bound of pilot pressure | quantity | Pressure | - | - |
| `pilot_pressure_min` | Lower bound of pilot pressure | quantity | Pressure | - | - |
| `control_flow_rate` | Value with unit for control flow rate | quantity | Flow rate | - | - |
| `temperature_medium_max` | Upper bound of temperature (medium) | quantity | Temperature | - | - |
| `temperature_medium_min` | Lower bound of temperature (medium) | quantity | Temperature | - | - |
| `temperature_range_medium_max` | Upper bound of temperature range (medium) | quantity | Temperature | - | - |
| `temperature_range_medium_min` | Lower bound of temperature range (medium) | quantity | Temperature | - | - |
| `door_opening_offset_top` | Offset top within door opening | decimal | - | - | - |
| `door_opening_offset_right` | Offset right within door opening | decimal | - | - | - |
| `viscosity` | Value with unit for viscosity | quantity | Dynamic viscosity | - | - |
| `viscosity_index_acc_to_din_iso_2909` | Value with unit for viscosity index (acc. to DIN ISO 2909) | quantity | any | - | - |
| `viscosity_class_acc_to_din_51519` | Value with unit for viscosity class (acc. to DIN 51519) | quantity | any | - | - |
| `volume` | Value with unit for volume | quantity | Mass per volume | - | - |
| `flow_rate_2` | Value with unit for flow rate | quantity | Flow rate | - | - |
| `flow_rate_free_blowing` | Value with unit for flow rate (free blowing) | quantity | Flow rate | - | - |
| `flow_rate_m3_h_max` | Upper bound of flow rate (m³/h) | quantity | Flow rate | - | - |
| `sealing_material` | Language-dependent wording for sealing material | ml_text | - | - | - |
| `active_power_emergency_power_system_max` | Upper bound of active power (emergency power system) | quantity | Power | - | - |
| `opening_pressure` | Value with unit for opening pressure | quantity | Pressure | - | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-063 Part properties: PLC, bus and building-automation data `[core]`
**Shall:** Seized Schematic shall provide the following properties (25 entries) on the exchange element `part` and `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `bacnet` | Language-dependent wording for BACnet | ml_text | - | - | - |
| `bacnet_number_of_hardware_interfaces` | Number of hardware interfaces within BACnet | integer | - | - | - |
| `bacnet_number_of_i_o_objects` | Number of i/o objects within BACnet | integer | - | - | - |
| `bacnet_service_in_accord_with_bacnet_specification` | Service in accord. with bacnet specification within BACnet | ml_text | - | - | - |
| `bacnet_device_profile_according_to_bacnet_specification` | Device profile according to bacnet specification within BACnet | ml_text | - | - | - |
| `bacnet_total_number_of_objects` | Total number of objects within BACnet | integer | - | - | - |
| `bacnet_standard` | Standard within BACnet | ml_text | - | - | - |
| `bacnet_product_function` | Product function within BACnet | ml_text | - | - | - |
| `bacnet_protocol` | Protocol within BACnet | ml_text | - | - | - |
| `bacnet_character_set_acc_to_bacnet_specification` | Character set acc. to bacnet specification within BACnet | ml_text | - | - | - |
| `cra_network_connectivity` | Network connectivity within CRA | text | - | - | - |
| `suitable_for_knx` | Usability with KNX | ml_text | - | - | - |
| `knx_knx_rf_compatible` | Knx-rf compatible within KNX | ml_text | - | - | - |
| `knx_compatible` | Compatible within KNX | ml_text | - | - | - |
| `knx_supports_eib_protocol` | Supports eib protocol within KNX | ml_text | - | - | - |
| `knx_supports_eib_protocol_outgoing` | Supports eib protocol, outgoing within KNX | ml_text | - | - | - |
| `knx_supports_eib_protocol_incoming` | Supports eib protocol, incoming within KNX | ml_text | - | - | - |
| `plc_device_data_length_outputs` | Data length (outputs) within PLC device | text | - | - | - |
| `plc_device_data_length_inputs` | Data length (inputs) within PLC device | text | - | - | - |
| `plc_subdevice_position_slot_module` | Position (slot / module) within PLC subdevice | text | - | ×12 | - |
| `plc_subdevice_data_length_outputs` | Data length (outputs) within PLC subdevice | text | - | ×12 | - |
| `plc_subdevice_data_length_inputs` | Data length (inputs) within PLC subdevice | text | - | ×12 | - |
| `plc_subdevice_device_description_index_in_file` | Device description: index in file within PLC subdevice | text | - | ×12 | - |
| `plc_subdevice_name` | Name within PLC subdevice | text | - | ×12 | - |
| `plc_subdevice_plc_type_designation` | Plc type designation within PLC subdevice | text | - | ×12 | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-064 Part properties: Graphics, macros and patterns `[core]`
**Shall:** Seized Schematic shall provide the following properties (34 entries) on the exchange element `part` and `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `connection_point_pattern` | Name of the connection point pattern attached to the part | text | - | - | - |
| `connection_point_pattern_offset_x_direction` | Offset x-direction within connection point pattern | decimal | - | - | - |
| `connection_point_pattern_offset_y_direction` | Offset y-direction within connection point pattern | decimal | - | - | - |
| `part_does_not_require_a_3d_macro` | Yes/no indicator: part does not require a 3D macro | boolean | - | - | - |
| `part_does_not_require_a_connection_point_pattern` | Yes/no indicator: part does not require a connection point pattern | boolean | - | - | - |
| `part_does_not_require_a_drilling_pattern` | Yes/no indicator: part does not require a drilling pattern | boolean | - | - | - |
| `description_connection_point_pattern` | Language-dependent wording for description (Connection point pattern) | ml_text | - | - | - |
| `description_drilling_pattern` | Language-dependent wording for description (Drilling pattern) | ml_text | - | - | - |
| `image_file` | Path to a picture of the part | text | - | - | - |
| `drilling_pattern` | Name of the drilling pattern attached to the part | text | - | - | - |
| `graphical_macro` | Default graphic macro used for graphical placement | text | - | - | - |
| `graphical_macro_preset_variant` | Preset variant within graphical macro | integer | - | - | - |
| `identifier_for_reports` | Free-form entry for identifier for reports | text | - | - | - |
| `hole_pattern` | Hole layout of the part | ml_text | - | - | - |
| `name_connection_point_pattern` | Free-form entry for name (connection point pattern) | text | - | - | - |
| `busbars_profile_geometry_d_x_h_3d_panel_layout_only` | Profile geometry d x h (3d panel layout only) within busbars | text | - | - | - |
| `schematic_macro` | Default symbol macro used when placing the part in schematics | text | - | - | - |
| `schematic_macro_gb_ccc` | Gb/ccc within schematic macro | text | - | - | - |
| `schematic_macro_gost` | Gost within schematic macro | text | - | - | - |
| `schematic_macro_iec` | Iec within schematic macro | text | - | - | - |
| `schematic_macro_nfpa_inch` | Nfpa inch within schematic macro | text | - | - | - |
| `schematic_macro_nfpa_mm` | Nfpa mm within schematic macro | text | - | - | - |
| `schematic_macro_preset_variant` | Preset variant within schematic macro | integer | - | - | - |
| `schematic_macro_preset_variant_for_gb_ccc` | Preset variant for gb/ccc within schematic macro | integer | - | - | - |
| `schematic_macro_preset_variant_for_gost` | Preset variant for gost within schematic macro | integer | - | - | - |
| `schematic_macro_preset_variant_for_iec` | Preset variant for iec within schematic macro | integer | - | - | - |
| `schematic_macro_preset_variant_for_nfpa_inch` | Preset variant for nfpa inch within schematic macro | integer | - | - | - |
| `schematic_macro_preset_variant_for_nfpa_mm` | Preset variant for nfpa mm within schematic macro | integer | - | - | - |
| `texture` | Image used to texture the part in 3D views | text | - | - | - |
| `wire_termination_processing_3d_panel_layout_default` | Whole-number setting for wire termination processing (3D panel layout, default) | integer | - | - | - |
| `schematic_macro_macro_for_company_standard` | Macro for company standard within schematic macro | text | - | ×n | - |
| `schematic_macro_name_for_company_standard` | Name for company standard within schematic macro | text | - | ×n | - |
| `schematic_macro_preset_variant_for_company_standard` | Preset variant for company standard within schematic macro | integer | - | ×n | - |
| `symbol_for_reports` | Free-form entry for symbol for reports | text | - | ×n | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-065 Part properties: Compliance, certification and sustainability `[core]`
**Shall:** Seized Schematic shall provide the following properties (59 entries) on the exchange element `part` and `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `atex_ii_gas_approval_present` | Gas approval present within ATEX II | boolean | - | - | - |
| `atex_ii_dust_approval_present` | Dust approval present within ATEX II | boolean | - | - | - |
| `atex_marking` | Free-form entry for ATEX marking | text | - | - | - |
| `type_of_certificate` | Kind or variant of certificate | ml_text | - | - | - |
| `type_examination_certificate` | Language-dependent wording for type examination certificate | ml_text | - | - | - |
| `fire_protection_properties` | Language-dependent wording for fire protection properties | ml_text | - | - | - |
| `co2_emission` | Value with unit for CO2 emission | quantity | Emission | - | - |
| `cra_security_by_design_concept` | 'security by design' concept within CRA | ml_text | - | - | - |
| `cra_authentication_method` | Authentication method within CRA | text | - | - | - |
| `cra_ce_marking` | Ce marking within CRA | boolean | - | - | - |
| `cra_firmware_signing` | Firmware signing within CRA | boolean | - | - | - |
| `cra_manufacturer_contact_for_security_messages` | Manufacturer contact for security messages within CRA | text | - | - | - |
| `cra_compliance` | Compliance within CRA | boolean | - | - | - |
| `cra_product_class` | Product class within CRA | text | - | - | - |
| `cra_reset_function_to_a_secure_state` | Reset function to a secure state within CRA | boolean | - | - | - |
| `cra_sbom_availability` | Sbom availability within CRA | boolean | - | - | - |
| `cra_vulnerability_management_available` | Vulnerability management available within CRA | boolean | - | - | - |
| `cra_default_password_available` | Default password available within CRA | boolean | - | - | - |
| `cra_end_of_support_cyber_security` | End-of-support cyber security within CRA | datetime | - | - | - |
| `cra_update_capability` | Update capability within CRA | ml_text | - | - | - |
| `cra_use_in_critical_infrastructure` | Use in critical infrastructure within CRA | boolean | - | - | - |
| `calibration_approval` | Language-dependent wording for calibration approval | ml_text | - | - | - |
| `energy_efficiency_class` | Language-dependent wording for energy efficiency class | ml_text | - | - | - |
| `energy_efficiency_class_motor` | Language-dependent wording for energy efficiency class (motor) | ml_text | - | - | - |
| `energy_efficiency_class_cn` | Language-dependent wording for energy efficiency class CN | ml_text | - | - | - |
| `energy_efficiency_class_us` | Language-dependent wording for energy efficiency class US | ml_text | - | - | - |
| `flame_resistance_according_to_standard` | Language-dependent wording for flame resistance (according to standard) | ml_text | - | - | - |
| `suitable_for_degree_of_protection_ip` | Usability with degree of protection (IP) | integer | - | - | - |
| `pcf_number_of_calculation_methods` | Number of calculation methods within PCF | quantity | Quantity | - | - |
| `pcf_calculation` | Calculation within PCF | quantity | any | - | - |
| `pcf_calculation_method` | Calculation method within PCF | quantity | any | - | - |
| `pcf_reference_value_for_the_calculation` | Reference value for the calculation within PCF | quantity | any | - | - |
| `pcf_co2_eq` | Co2-eq within PCF | quantity | any | - | - |
| `pcf_life_cycle_phase` | Life cycle phase within PCF | quantity | any | - | - |
| `pcf_quantity_for_the_calculation` | Quantity for the calculation within PCF | quantity | any | - | - |
| `pcf_address_for_delivery_of_goods` | Address for delivery of goods within PCF | quantity | any | - | - |
| `sound_pressure_level_acc_to_iso_20145` | Value with unit for sound pressure level acc. to ISO 20145 | quantity | Sound pressure | - | - |
| `sound_insulation` | Value with unit for sound insulation | quantity | Sound pressure | - | - |
| `degree_of_protection_ip` | Free-form entry for degree of protection (IP) | text | - | - | - |
| `degree_of_protection_ip_evaluation_electronics` | Evaluation electronics within degree of protection (IP) | text | - | - | - |
| `degree_of_protection_ip_front_side` | Front side within degree of protection (IP) | text | - | - | - |
| `degree_of_protection_ip_measuring_head` | Measuring head within degree of protection (IP) | text | - | - | - |
| `degree_of_protection_ip_mounted` | Mounted within degree of protection (IP) | text | - | - | - |
| `degree_of_protection_ip_rear_side` | Rear side within degree of protection (IP) | text | - | - | - |
| `protection_type_class_motor` | Free-form entry for protection type class (motor) | text | - | - | - |
| `tcf_number_of_calculation_methods` | Number of calculation methods within TCF | quantity | Quantity | - | - |
| `tcf_calculation` | Calculation within TCF | quantity | any | - | - |
| `tcf_calculation_method` | Calculation method within TCF | quantity | any | - | - |
| `tcf_reference_value_for_the_calculation` | Reference value for the calculation within TCF | quantity | any | - | - |
| `tcf_co2_eq` | Co2-eq within TCF | quantity | any | - | - |
| `tcf_quantity_for_the_calculation` | Quantity for the calculation within TCF | quantity | any | - | - |
| `tcf_processes_for_greenhouse_gas_emissions_in_a_transport` | Processes for greenhouse gas emissions in a transport service within TCF | quantity | any | - | - |
| `tcf_address_for_delivery_of_goods` | Address for delivery of goods within TCF | quantity | any | - | - |
| `tcf_address_for_acceptance_of_goods` | Address for acceptance of goods within TCF | quantity | any | - | - |
| `certification_atex_identifier` | Atex identifier within certification | text | - | - | - |
| `certification_general` | General within certification | text | - | - | - |
| `certification_ce` | Ce within certification | boolean | - | - | - |
| `certification_ul_file_number` | Ul file number within certification | text | - | - | - |
| `certification_vde` | Vde within certification | text | - | - | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-066 Part properties: Design, operation and application data `[core]`
**Shall:** Seized Schematic shall provide the following properties (31 entries) on the exchange element `part` and `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `switch_on_time` | Value with unit for switch-on time | quantity | Time | - | - |
| `number_of_attachment_point_types` | Count of attachment point types | quantity | Quantity | - | - |
| `number_of_attachment_points` | Count of attachment points | quantity | Quantity | - | - |
| `number_of_connectable_valves` | Count of connectable valves | integer | - | - | - |
| `type_of_control` | Kind or variant of control | ml_text | - | - | - |
| `type_of_control_command_transmission` | Kind or variant of control (command transmission) | ml_text | - | - | - |
| `type_of_control_technology` | Kind or variant of control (technology) | ml_text | - | - | - |
| `type_of_attachment_point` | Kind or variant of attachment point | ml_text | - | - | - |
| `part_must_be_configured_before_use` | Yes/no indicator: part must be configured before use | boolean | - | - | - |
| `design_of_attachment_point` | Language-dependent wording for design of attachment point | ml_text | - | - | - |
| `design` | Language-dependent wording for design | ml_text | - | - | - |
| `type_of_construction` | Kind or variant of construction | ml_text | - | - | - |
| `type_of_construction_device` | Kind or variant of construction: Device | ml_text | - | - | - |
| `stress` | Free-form entry for stress | text | - | - | - |
| `type_of_operation` | Kind or variant of operation | ml_text | - | - | - |
| `up_to_level` | Whole-number setting for up to level | integer | - | - | - |
| `throughput` | Value with unit for throughput | quantity | Flow rate | - | - |
| `emc_version_available` | Yes/no indicator: EMC version available | boolean | - | - | - |
| `operating_mode` | Language-dependent wording for operating mode | ml_text | - | - | - |
| `operating_area` | Language-dependent wording for operating area | ml_text | - | - | - |
| `possible_uses` | Language-dependent wording for possible uses | ml_text | - | - | - |
| `operating_location` | Language-dependent wording for operating location | ml_text | - | - | - |
| `electrical_interface` | Language-dependent wording for electrical interface | ml_text | - | - | - |
| `electronic_control_available` | Language-dependent wording for electronic control available | ml_text | - | - | - |
| `external_placement` | Yes/no indicator: external placement | boolean | - | - | - |
| `function_group` | Free-form entry for function group | text | - | - | - |
| `suitable_as_monitoring_device` | Language-dependent wording for suitable as monitoring device | ml_text | - | - | - |
| `suitable_for_pcf_hcs_fiber_230_um` | Usability with PCF / HCS fiber 230 µm | quantity | Length | - | - |
| `device_class` | Language-dependent wording for device class | ml_text | - | - | - |
| `characteristic_curve` | Language-dependent wording for characteristic curve | ml_text | - | - | - |
| `routing_direction_default` | Choice from a fixed list for routing direction (default) | enum | - | - | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-067 Part properties: Audit trail and origin `[core]`
**Shall:** Seized Schematic shall provide the following properties (17 entries) on the exchange element `part` and `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `catalog_portal_import_date` | Point in time for catalog portal import date | datetime | - | - | computed |
| `creator` | User who created the record | text | - | - | computed |
| `creator_creation_date` | Free-form entry for creator / Creation date | text | - | - | computed |
| `creator_creation_date_connection_point_pattern` | Free-form entry for creator / Creation date (connection point pattern) | text | - | - | computed |
| `creator_creation_date_drilling_pattern` | Free-form entry for creator / Creation date (drilling pattern) | text | - | - | computed |
| `creator_creation_date_accessory_list` | Free-form entry for creator / Creation date (accessory list) | text | - | - | computed |
| `creator_creation_date_accessory_placement` | Free-form entry for creator / Creation date (accessory placement) | text | - | - | computed |
| `creation_date_utc` | Creation timestamp in UTC | datetime | - | - | computed |
| `last_editor` | User who last modified the record | text | - | - | computed |
| `last_editor_modification_date` | Free-form entry for last editor / Modification date | text | - | - | computed |
| `last_editor_modification_date_address` | Free-form entry for last editor / Modification date (address) | text | - | - | computed |
| `last_editor_modification_date_connection_point_pattern` | Free-form entry for last editor / Modification date (connection point pattern) | text | - | - | computed |
| `last_editor_modification_date_drilling_pattern` | Free-form entry for last editor / Modification date (drilling pattern) | text | - | - | computed |
| `last_editor_modification_date_accessory_list` | Free-form entry for last editor / Modification date (accessory list) | text | - | - | computed |
| `last_editor_modification_date_accessory_placement` | Free-form entry for last editor / Modification date (accessory placement) | text | - | - | computed |
| `origin_database` | Free-form entry for origin database | text | - | - | computed |
| `modification_date_utc` | Last-change timestamp in UTC | datetime | - | - | computed |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-068 Variant-only properties: Identification, commercial and logistics data `[core]`
**Shall:** Seized Schematic shall provide the following properties (4 entries) on the exchange element `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `cable_type_type_designation` | Free-form entry for cable type / type designation | text | - | - | - |
| `object_description` | Free-form entry for object description | text | - | - | - |
| `variant` | Variant identifier | text | - | - | - |
| `version` | Version label of the record | text | - | - | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-069 Variant-only properties: Electrical ratings `[core]`
**Shall:** Seized Schematic shall provide the following properties (9 entries) on the exchange element `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `tripping_current` | Value with unit for tripping current | quantity | Amperage | - | - |
| `holding_power` | Value with unit for holding power | quantity | Power | - | - |
| `short_circuit_proof` | Yes/no indicator: short-circuit proof | boolean | - | - | - |
| `max_power_dissipation` | Upper bound of power dissipation | quantity | Power | - | - |
| `switching_capacity_2` | Value with unit for switching capacity | quantity | Power | - | - |
| `voltage` | Operating voltage | quantity | Voltage | - | - |
| `voltage_type` | Free-form entry for voltage type | text | - | - | - |
| `power_supply_2` | Yes/no indicator: power supply | boolean | - | - | - |
| `current` | Operating current | quantity | Amperage | - | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-070 Variant-only properties: Dimensions, mounting and material data `[core]`
**Shall:** Seized Schematic shall provide the following properties (15 entries) on the exchange element `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `outside_diameter` | Value with unit for outside diameter | quantity | Length | - | - |
| `color` | Colour of the part | ml_text | - | - | - |
| `weight_length` | Value with unit for weight / length | quantity | Mass per length | - | - |
| `inner_diameter` | Value with unit for inner diameter | quantity | Length | - | - |
| `copper_weight` | Value with unit for copper weight | quantity | any | - | - |
| `length_prefabricated` | Numeric measure for length (prefabricated) | decimal | - | - | - |
| `mounting_panel_usable_width` | Usable width within mounting panel | decimal | - | - | - |
| `mounting_panel_usable_height` | Usable height within mounting panel | decimal | - | - | - |
| `mounting_panel_max_mounting_depth` | Max. mounting depth within mounting panel | decimal | - | - | - |
| `mounting_panel_mounting_space` | Mounting space within mounting panel | decimal | - | - | - |
| `door_usable_width` | Usable width within door | decimal | - | - | - |
| `door_usable_height` | Usable height within door | decimal | - | - | - |
| `door_max_mounting_depth` | Max. mounting depth within door | decimal | - | - | - |
| `door_mounting_space` | Mounting space within door | decimal | - | - | - |
| `material` | Principal material | ml_text | - | - | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-071 Variant-only properties: Connection and cable data `[core]`
**Shall:** Seized Schematic shall provide the following properties (35 entries) on the exchange element `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `connection_point` | Free-form entry for connection point | text | - | - | - |
| `connection_dimension_source` | Value with unit for connection dimension source | quantity | any | - | - |
| `connection_dimension_target` | Value with unit for connection dimension target | quantity | any | - | - |
| `connection_point_cross_section` | Value with unit for connection point cross-section | quantity | any | - | - |
| `unit_for_connection_cross_section_diameter` | Choice from a fixed list for unit for connection cross-section / diameter | enum | - | - | - |
| `fluid_process_engineering_wall_thickness_of_the_connection` | Value with unit for fluid / process engineering Wall thickness of the connection | quantity | Length | - | - |
| `thread` | Thread specification | text | - | - | - |
| `cable_assignment_diagram_form` | Free-form entry for cable assignment diagram form | text | - | - | - |
| `terminals_awg_to` | Awg to within terminals | text | - | - | - |
| `terminals_awg_from` | Awg from within terminals | text | - | - | - |
| `terminals_cross_section_to` | Cross-section to within terminals | quantity | Area | - | - |
| `terminals_cross_section_from` | Cross-section from within terminals | quantity | Area | - | - |
| `terminals_voltage_csa` | Voltage csa within terminals | quantity | Voltage | - | - |
| `terminals_voltage_iec` | Voltage iec within terminals | quantity | Voltage | - | - |
| `terminals_voltage_ul` | Voltage ul within terminals | quantity | Voltage | - | - |
| `terminals_current_csa` | Current csa within terminals | quantity | Amperage | - | - |
| `terminals_current_iec` | Current iec within terminals | quantity | Amperage | - | - |
| `terminals_current_ul` | Current ul within terminals | quantity | Amperage | - | - |
| `min_bending_radius` | Lower bound of bending radius | quantity | Length | - | - |
| `coil_voltage` | Voltage within coil | quantity | Voltage | - | - |
| `plugs_pin_arrangement` | Pin arrangement within plugs | text | - | - | - |
| `plugs_connecting_technique` | Connecting technique within plugs | ml_text | - | - | - |
| `plugs_number_of_pins` | Number of pins within plugs | text | - | - | - |
| `plugs_type_of_construction` | Type of construction within plugs | ml_text | - | - | - |
| `plugs_coding` | Coding within plugs | text | - | - | - |
| `plugs_creepage_distance` | Creepage distance within plugs | quantity | Length | - | - |
| `plugs_clearance` | Clearance within plugs | quantity | Length | - | - |
| `plugs_standard_inverse` | Standard / inverse within plugs | text | - | - | - |
| `plugs_pin_type` | Pin type within plugs | ml_text | - | - | - |
| `plugs_leading_pins` | Leading pins within plugs | text | - | - | - |
| `connection_unit_for_connection_cross_section_diameter` | Unit for connection cross-section / diameter within connection | integer | - | - | - |
| `number_of_connections` | Count of connections | text | - | - | - |
| `no_of_connections_and_cross_section_diameter` | Value with unit for no. of connections and cross-section / diameter | quantity | any | - | - |
| `connection_cross_section_diameter` | Cross-section / diameter within connection | quantity | Length | - | - |
| `connection_type` | Free-form entry for connection type | text | - | - | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-072 Variant-only properties: Fluid, process and measuring data `[core]`
**Shall:** Seized Schematic shall provide the following properties (7 entries) on the exchange element `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `flow` | Numeric measure for flow | decimal | - | - | - |
| `length_of_stroke` | Value with unit for length of stroke | quantity | Length | - | - |
| `max_working_pressure` | Upper bound of working pressure | decimal | - | - | - |
| `nominal_pressure_level` | Rated value for pressure level | text | - | - | - |
| `nominal_size` | Rated value for size | text | - | - | - |
| `control_range` | Numeric measure for control range | decimal | - | - | - |
| `pipe_class` | Free-form entry for pipe class | text | - | - | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-073 Variant-only properties: PLC, bus and building-automation data `[core]`
**Shall:** Seized Schematic shall provide the following properties (12 entries) on the exchange element `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `address_range_2_legacy_plc_tool` | Free-form entry for address range 2 (legacy PLC tool) | text | - | - | - |
| `address_range_legacy_plc_tool` | Free-form entry for address range (legacy PLC tool) | text | - | - | - |
| `drive_device_type` | Device type within drive | text | - | - | - |
| `bus_coupler_head_station` | Yes/no indicator: bus coupler / head station | boolean | - | - | - |
| `bus_distribution_device` | Yes/no indicator: bus distribution device | boolean | - | - | - |
| `cpu` | Yes/no indicator: CPU | boolean | - | - | - |
| `device_description_file_name` | File name within device description | text | - | - | - |
| `device_description_index_in_file` | Index in file within device description | text | - | - | - |
| `plc_device_templateidentifier` | Templateidentifier within PLC device | text | - | - | - |
| `plc_card_is_placed_on_head_station` | Yes/no indicator: PLC card is placed on head station | boolean | - | - | - |
| `plc_station_type` | Type within PLC station | text | - | - | - |
| `plc_type_designation` | Free-form entry for PLC type designation | text | - | - | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-074 Variant-only properties: Graphics, macros and patterns `[core]`
**Shall:** Seized Schematic shall provide the following properties (1 entries) on the exchange element `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `cable_conduit_designation_in_graphic` | Designation in graphic within cable / Conduit | ml_text | - | - | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-075 Variant-only properties: Compliance, certification and sustainability `[core]`
**Shall:** Seized Schematic shall provide the following properties (3 entries) on the exchange element `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `intrinsically_safe` | Yes/no indicator: intrinsically safe | boolean | - | - | - |
| `terminals_degree_of_protection` | Degree of protection within terminals | ml_text | - | - | - |
| `standard` | Standard the part complies with | text | - | - | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-076 Variant-only properties: Design, operation and application data `[core]`
**Shall:** Seized Schematic shall provide the following properties (3 entries) on the exchange element `variant`, written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `distributed_placement_of_assembly` | Yes/no indicator: distributed placement of assembly | boolean | - | - | - |
| `distributed_placement_of_module` | Whole-number setting for distributed placement of module | integer | - | - | - |
| `technical_characteristics` | Value with unit for technical characteristics | quantity | any | - | - |
**Acceptance:** Each listed key can be set in the parts database, exported as an attribute and re-imported unchanged; read-only keys are ignored on normal import.
### FDEF-077 Free properties `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `free-property` (4 source attributes, 4 keys), written as XML attributes of the same name. Free properties carry a caption, a value and a unit and are shown as-is on reports.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `property_index` | Slot number of the entry, up to one thousand slots | integer | - | - | - |
| `free_properties_displayed_name` | Displayed name within free properties | ml_text | - | - | - |
| `free_properties_value` | Value within free properties | ml_text | - | - | - |
| `free_properties_unit` | Unit within free properties | text | - | - | - |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-078 User-defined property values `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `user-property` (3 source attributes, 3 keys), written as XML attributes of the same name. Each entry binds a value to a property definition (see the property definition element) by its identifying name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `user_defined_properties_identifying_name` | Identifying name within user-defined properties | text | - | - | - |
| `property_index` | Slot number of the entry, up to one thousand slots | integer | - | - | - |
| `user_defined_properties_value` | Value within user-defined properties | ml_text | - | - | - |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-079 Drilling pattern reference offsets `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `drilling-pattern-ref-item` (4 source attributes, 4 keys), written as XML attributes of the same name. A part may refer to a named drilling pattern at one or several offsets.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `offset_x_direction_drilling_pattern` | Numeric measure for offset X direction (drilling pattern) | decimal | - | - | - |
| `offset_y_direction_drilling_pattern` | Numeric measure for offset Y direction (drilling pattern) | decimal | - | - | - |
| `name_drilling_pattern` | Free-form entry for name (drilling pattern) | text | - | - | - |
| `position` | Order of the entry inside its parent element | integer | - | - | - |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-080 Accessory assignments on a part `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `accessory-item` (7 source attributes, 7 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `required` | Accessory must always be added together with the part | boolean | - | - | - |
| `part_number_name` | Part number or name of the referenced part | text | - | - | - |
| `variant` | Free-form entry for variant | text | - | - | - |
| `record_type` | Whole-number setting for record type | integer | - | - | - |
| `accessory_placement` | Free-form entry for accessory placement | text | - | - | - |
| `position` | Order of the entry inside its parent element | integer | - | - | - |
| `variant_assembly_module` | Variant of the parent assembly or module that owns the entry | text | - | - | - |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-081 Custom attribute list entries `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `attribute-item` (2 source attributes, 2 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `property_index` | Slot number of the entry, up to one thousand slots | integer | - | - | - |
| `attribute` | Free-form entry for attribute | text | - | - | - |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-082 Function templates `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `function-template` (32 source attributes, 31 keys), written as XML attributes of the same name. The three taxonomy references name a category, group and definition of FDEF-001 by their keys.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `category_function_data` | Taxonomy category the template targets | enum | - | - | - |
| `group_function_data` | Taxonomy group the template targets | enum | - | - | - |
| `function_definition_function_data` | Taxonomy definition the template targets | enum | - | - | - |
| `set_manually` | Template was assigned by hand, not derived automatically | boolean | - | - | - |
| `not_allowed_as_main_function` | Function may not serve as the main function of a device | boolean | - | - | - |
| `technical_characteristics` | Rating text such as contact load, or potential type for cables | quantity | any | - | - |
| `terminal_or_pin_designation` | Free-form entry for terminal or pin designation | text | - | - | - |
| `terminal_pin_description` | Free-form entry for terminal / pin description | text | - | - | - |
| `terminal_category` | Choice from a fixed list for terminal category | enum | - | - | - |
| `terminal_with_led` | Terminal carries an indicator lamp | boolean | - | - | - |
| `description` | Language-dependent wording for description | ml_text | - | - | - |
| `terminal_with_plug_in_adapter` | Terminal is built as a plug-in adapter | boolean | - | - | - |
| `bus_system` | Choice from a fixed list for bus system | enum | - | - | - |
| `labeling_type` | Free-form entry for labeling type | text | - | - | - |
| `connection_dimension` | Value with unit for connection dimension | quantity | any | - | - |
| `plc_subdevice_index` | Index within PLC subdevice | integer | - | - | - |
| `signal_range` | Electrical or pneumatic range of the signal | text | - | - | - |
| `bus_interface_name` | Name within bus interface | text | - | - | - |
| `pipe_class` | Pipe class governing line parts at this connection | text | - | - | - |
| `connection_point_designations` | Free-form entry for connection point designations | text | - | - | - |
| `symbol` | Symbol assigned to the template | text | - | - | - |
| `additional_data_index` | Free-form entry for additional-data index | text | - | ×2 | - |
| `subordinate_device_tag_identifier` | Free-form entry for subordinate device tag / identifier | text | - | - | - |
| `safety_function` | Function is relevant to a safety function | boolean | - | - | - |
| `connection_point_descriptions` | Free-form entry for connection point descriptions | text | - | - | - |
| `symbol_macro` | Symbol macro assigned to the template | text | - | - | - |
| `connection_point_cross_section_diameter` | Value with unit for connection point cross-section / diameter | quantity | any | - | - |
| `template_group_multi_line` | Groups several template rows that describe one multi-line device | text | - | - | - |
| `conductor_start` | Reference to the conductor attached at the start | text | - | - | - |
| `conductor_end` | Reference to the conductor attached at the end | text | - | - | - |
| `position` | Order of the entry inside its parent element | integer | - | - | - |


Meaning of the shared slots by product group (own summary): the template carries four generic slots whose role depends on the part's product group.

| product group | rating slot | connection designations slot | first additional-data index | second additional-data index | terminal-or-pin slot |
|---|---|---|---|---|---|
| General | technical rating text | connection point designations | unused | unused | unused |
| Cables | potential type (selection) | conductor colour or number | index of the shielding conductor | pair index | conductor cross-section or diameter |
| Relay / contactor | technical rating text | connection point designations | contact or coil index | unused | unused |
| Plugs | unused | connection point designations | unused | unused | pin designation |
| Terminals | unused | connection point designations | level | unused | terminal designation |
| PLC | unused | connection point designations | channel designation | unused | plug designation |

Multi-valued connection designations are separated by a line break.
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-083 Assembly and module members `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange elements `assembly-item`, `module-item` (10 source attributes, 10 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part_number` | Part number of the referenced part | text | - | - | - |
| `variant` | Free-form entry for variant | text | - | - | - |
| `quantity` | Number of units of the referenced part | integer | - | - | - |
| `length` | Numeric measure for length | decimal | - | - | - |
| `device_tag` | Free-form entry for device tag | text | - | - | - |
| `device_tag_identifier` | Free-form entry for device tag identifier | text | - | - | - |
| `item_number` | Position number shown in lists | text | - | - | - |
| `supplementary_text` | Extra remark shown beside the entry | text | - | - | - |
| `position` | Order of the entry inside its parent element | integer | - | - | - |
| `variant_assembly_module` | Variant of the parent assembly or module that owns the entry | text | - | - | - |
**Acceptance:** Each key round-trips through export and import on the named elements.
### FDEF-084 Keep-out areas on mounting surfaces `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `keep-out-area` (7 source attributes, 7 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `x_position` | Numeric measure for x position | decimal | - | - | - |
| `y_position` | Numeric measure for y position | decimal | - | - | - |
| `front` | Yes/no indicator: front | boolean | - | - | - |
| `width` | Numeric measure for width | decimal | - | - | - |
| `height` | Numeric measure for height | decimal | - | - | - |
| `type` | Whole-number setting for type | integer | - | - | - |
| `position` | Order of the entry inside its parent element | integer | - | - | - |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-085 Doors of enclosure parts `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `door-item` (6 source attributes, 6 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `x_position` | Numeric measure for x position | decimal | - | - | - |
| `y_position` | Numeric measure for y position | decimal | - | - | - |
| `z_position` | Numeric measure for z position | decimal | - | - | - |
| `door_part_number` | Part number within door | text | - | - | - |
| `door_variant` | Variant within door | text | - | - | - |
| `position` | Order of the entry inside its parent element | integer | - | - | - |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-086 Mounting panels of enclosure parts `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `panel-item` (8 source attributes, 8 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `x_position` | Numeric measure for x position | decimal | - | - | - |
| `y_position` | Numeric measure for y position | decimal | - | - | - |
| `z_position` | Numeric measure for z position | decimal | - | - | - |
| `mounting_location` | Choice from a fixed list for mounting location | enum | - | - | - |
| `angle` | Numeric measure for angle | decimal | - | - | - |
| `mounting_panel_part_number` | Part number within mounting panel | text | - | - | - |
| `mounting_panel_variant` | Variant within mounting panel | text | - | - | - |
| `position` | Order of the entry inside its parent element | integer | - | - | - |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-087 Mounting rails of enclosure parts `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `rail-item` (7 source attributes, 7 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `x_position` | Numeric measure for x position | decimal | - | - | - |
| `y_position` | Numeric measure for y position | decimal | - | - | - |
| `z_position` | Numeric measure for z position | decimal | - | - | - |
| `mounting_rail_part_number` | Part number within mounting rail | text | - | - | - |
| `mounting_rail_variant` | Variant within mounting rail | text | - | - | - |
| `length` | Numeric measure for length | decimal | - | - | - |
| `position` | Order of the entry inside its parent element | integer | - | - | - |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-088 Safety-related values `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `safety-value` (20 source attributes, 20 keys), written as XML attributes of the same name. The five hierarchy levels group rows into a tree for safety function reports; input, output and logic mark the subsystem role.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `safety_related_values_hierarchy_level_1` | Hierarchy level 1 within safety-related values | ml_text | - | - | - |
| `safety_related_values_hierarchy_level_2` | Hierarchy level 2 within safety-related values | ml_text | - | - | - |
| `safety_related_values_hierarchy_level_3` | Hierarchy level 3 within safety-related values | ml_text | - | - | - |
| `safety_related_values_hierarchy_level_4` | Hierarchy level 4 within safety-related values | ml_text | - | - | - |
| `safety_related_values_hierarchy_level_5` | Hierarchy level 5 within safety-related values | ml_text | - | - | - |
| `safety_related_values_input_collect` | Input (collect) within safety-related values | boolean | - | - | - |
| `safety_related_values_output_react` | Output (react) within safety-related values | boolean | - | - | - |
| `safety_related_values_logic_generate_report` | Logic (generate report) within safety-related values | boolean | - | - | - |
| `safety_related_values_pl` | Pl within safety-related values | text | - | - | - |
| `safety_related_values_sil_cl` | Sil cl within safety-related values | text | - | - | - |
| `safety_related_values_pfhd` | Pfhd within safety-related values | decimal | - | - | - |
| `safety_related_values_tmt1` | Tmt1 within safety-related values | decimal | - | - | - |
| `safety_related_values_mttfd` | Mttfd within safety-related values | decimal | - | - | - |
| `safety_related_values_lambda_d` | Lambda-d within safety-related values | decimal | - | - | - |
| `safety_related_values_mttf` | Mttf within safety-related values | decimal | - | - | - |
| `safety_related_values_mtbf` | Mtbf within safety-related values | decimal | - | - | - |
| `safety_related_values_rdf` | Rdf within safety-related values | decimal | - | - | - |
| `safety_related_values_b10` | B10 within safety-related values | decimal | - | - | - |
| `safety_related_values_b10_d` | B10 d within safety-related values | decimal | - | - | - |
| `internal_unique_id` | Unique id within internal | integer | - | - | computed |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-089 Accessory lists `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `accessory-list` (9 source attributes, 9 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `name_accessory_list` | Free-form entry for name (accessory list) | text | - | - | - |
| `creator_creation_date_accessory_list` | Free-form entry for creator / Creation date (accessory list) | text | - | - | computed |
| `description_accessory_list` | Language-dependent wording for description (Accessory list) | ml_text | - | - | - |
| `last_editor_modification_date_accessory_list` | Free-form entry for last editor / Modification date (accessory list) | text | - | - | computed |
| `last_editor` | Free-form entry for last editor | text | - | - | computed |
| `creator` | Free-form entry for creator | text | - | - | computed |
| `creation_date_utc` | Point in time for creation date (UTC) | datetime | - | - | computed |
| `modification_date_utc` | Point in time for modification date (UTC) | datetime | - | - | computed |
| `insert_complete_accessory_list` | Yes/no indicator: insert complete accessory list | boolean | - | - | - |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-090 Accessory list entries `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `accessory-list-item` (4 source attributes, 4 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `accessory_placement` | Free-form entry for accessory placement | text | - | - | - |
| `part_number` | Part number of the referenced part | text | - | - | - |
| `variant` | Free-form entry for variant | text | - | - | - |
| `position` | Order of the entry inside its parent element | integer | - | - | - |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-091 Accessory placements `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `accessory-placement` (8 source attributes, 8 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `name_accessory_placement` | Free-form entry for name (accessory placement) | text | - | - | - |
| `creator_creation_date_accessory_placement` | Free-form entry for creator / Creation date (accessory placement) | text | - | - | computed |
| `description_accessory_placement` | Language-dependent wording for description (accessory placement) | ml_text | - | - | - |
| `last_editor_modification_date_accessory_placement` | Free-form entry for last editor / Modification date (accessory placement) | text | - | - | computed |
| `last_editor` | Free-form entry for last editor | text | - | - | computed |
| `creator` | Free-form entry for creator | text | - | - | computed |
| `creation_date_utc` | Point in time for creation date (UTC) | datetime | - | - | computed |
| `modification_date_utc` | Point in time for modification date (UTC) | datetime | - | - | computed |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-092 Accessory placement items `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `accessory-placement-item` (8 source attributes, 8 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `installation_variant` | Free-form entry for installation variant | text | - | - | - |
| `base_point` | Whole-number setting for base point | integer | - | - | - |
| `rotation` | Numeric measure for rotation | decimal | - | - | - |
| `offset_in_x_direction` | Numeric measure for offset in X-direction | decimal | - | - | - |
| `offset_in_y_direction` | Numeric measure for offset in Y-direction | decimal | - | - | - |
| `offset_in_z_direction` | Numeric measure for offset in Z-direction | decimal | - | - | - |
| `can_be_moved` | Yes/no indicator: can be moved | boolean | - | - | - |
| `position` | Order of the entry inside its parent element | integer | - | - | - |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-093 Drilling patterns `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `drilling-pattern` (9 source attributes, 9 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `name` | Free-form entry for name | text | - | - | - |
| `creator_creation_date_drilling_pattern` | Free-form entry for creator / Creation date (drilling pattern) | text | - | - | computed |
| `description_drilling_pattern` | Language-dependent wording for description (Drilling pattern) | ml_text | - | - | - |
| `last_editor_modification_date_drilling_pattern` | Free-form entry for last editor / Modification date (drilling pattern) | text | - | - | computed |
| `drilling_pattern_variant` | Free-form entry for drilling pattern variant | text | - | - | - |
| `last_editor` | Free-form entry for last editor | text | - | - | computed |
| `creator` | Free-form entry for creator | text | - | - | computed |
| `creation_date_utc` | Point in time for creation date (UTC) | datetime | - | - | computed |
| `modification_date_utc` | Point in time for modification date (UTC) | datetime | - | - | computed |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-094 Drilling pattern items `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `drilling-pattern-item` (14 source attributes, 14 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `drill_type` | Choice from a fixed list for drill type | enum | - | - | - |
| `subtype` | Choice from a fixed list for subtype | enum | - | - | - |
| `outline_name` | Free-form entry for outline name | text | - | - | - |
| `x_position` | Numeric measure for x position | decimal | - | - | - |
| `y_position` | Numeric measure for y position | decimal | - | - | - |
| `angle` | Numeric measure for angle | decimal | - | - | - |
| `1st_dimension` | Numeric measure for 1st dimension | decimal | - | - | - |
| `2nd_dimension` | Numeric measure for 2nd dimension | decimal | - | - | - |
| `3rd_dimension` | Numeric measure for 3rd dimension | decimal | - | - | - |
| `repetitive_spacing` | Numeric measure for repetitive spacing | decimal | - | - | - |
| `end_spacing` | Numeric measure for end spacing | decimal | - | - | - |
| `drill_every_n_th_hole` | Whole-number setting for drill every n-th hole | integer | - | - | - |
| `always_make` | Yes/no indicator: always make | boolean | - | - | - |
| `internal_position_in_drilling_pattern` | Position in drilling pattern within internal | integer | - | - | computed |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-095 Connection point patterns `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `connection-pattern` (13 source attributes, 13 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `name_connection_point_pattern` | Free-form entry for name (connection point pattern) | text | - | - | - |
| `additional_length_default` | Numeric measure for additional length (default) | decimal | - | - | - |
| `creator_creation_date_connection_point_pattern` | Free-form entry for creator / Creation date (connection point pattern) | text | - | - | computed |
| `description_connection_point_pattern` | Language-dependent wording for description (Connection point pattern) | ml_text | - | - | - |
| `routing_direction_default` | Choice from a fixed list for routing direction (default) | enum | - | - | - |
| `last_editor_modification_date_connection_point_pattern` | Free-form entry for last editor / Modification date (connection point pattern) | text | - | - | computed |
| `connection_dimension_default` | Value with unit for connection dimension (default) | quantity | any | - | - |
| `wire_termination_processing_3d_panel_layout_default` | Whole-number setting for wire termination processing (3D panel layout, default) | integer | - | - | - |
| `connection_category_default` | Choice from a fixed list for connection category (default) | enum | - | - | - |
| `last_editor` | Free-form entry for last editor | text | - | - | computed |
| `creator` | Free-form entry for creator | text | - | - | computed |
| `creation_date_utc` | Point in time for creation date (UTC) | datetime | - | - | computed |
| `modification_date_utc` | Point in time for modification date (UTC) | datetime | - | - | computed |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-096 Connection point pattern items `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `connection-pattern-item` (44 source attributes, 44 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `connection_point_designation` | Free-form entry for connection point designation | text | - | - | - |
| `x_position` | Numeric measure for x position | coordinate | length | - | - |
| `y_position` | Numeric measure for y position | coordinate | length | - | - |
| `z_position` | Numeric measure for z position | coordinate | length | - | - |
| `routing_direction` | Whole-number setting for routing direction | integer | - | - | - |
| `additional_length` | Numeric measure for additional length | coordinate | - | - | - |
| `wire_termination_processing_3d_panel_layout` | Whole-number setting for wire termination processing (3D panel layout) | integer | - | - | - |
| `min_cross_section` | Lower bound of cross-section | coordinate | area | - | - |
| `max_cross_section` | Upper bound of cross-section | coordinate | area | - | - |
| `max_number_of_connections` | Upper bound of number of connections | integer | - | - | - |
| `dual_sleeve_prescribed` | Yes/no indicator: dual sleeve prescribed | boolean | - | - | - |
| `connection_category` | Whole-number setting for connection category | integer | - | - | - |
| `connection_dimension` | Value with unit for connection dimension | quantity | any | - | - |
| `plug_designation` | Free-form entry for plug designation | text | - | - | - |
| `level` | Whole-number setting for level | integer | - | - | - |
| `internal_external_index` | Whole-number setting for internal / External index | integer | - | - | computed |
| `x_vector` | Numeric measure for x vector | coordinate | length | - | - |
| `y_vector` | Numeric measure for y vector | coordinate | length | - | - |
| `z_vector` | Numeric measure for z vector | coordinate | length | - | - |
| `internal_position_connection_point_pattern` | Position (connection point pattern) within internal | integer | - | - | computed |
| `min_awg` | Lower bound of AWG | text | - | - | - |
| `max_awg` | Upper bound of AWG | text | - | - | - |
| `socket_size` | Free-form entry for socket size | text | - | - | - |
| `bus_interface_name` | Name within bus interface | text | - | - | - |
| `min_tightening_torque` | Lower bound of tightening torque | decimal | - | - | - |
| `max_tightening_torque` | Upper bound of tightening torque | decimal | - | - | - |
| `stripping_length` | Numeric measure for stripping length | decimal | - | - | - |
| `x_position_tool` | Tool within x position | coordinate | length | - | - |
| `y_position_tool` | Tool within y position | coordinate | length | - | - |
| `z_position_tool` | Tool within z position | coordinate | length | - | - |
| `x_vector_tool` | Tool within x vector | coordinate | length | - | - |
| `y_vector_tool` | Tool within y vector | coordinate | length | - | - |
| `z_vector_tool` | Tool within z vector | coordinate | length | - | - |
| `shaft_diameter` | Numeric measure for shaft diameter | decimal | - | - | - |
| `clamping_space_offset` | Numeric measure for clamping space offset | decimal | - | - | - |
| `x_starting_point_clamping_space` | Clamping space within x starting point | coordinate | length | - | - |
| `y_starting_point_clamping_space` | Clamping space within y starting point | coordinate | length | - | - |
| `z_starting_point_clamping_space` | Clamping space within z starting point | coordinate | length | - | - |
| `x_end_point_clamping_space` | Clamping space within x end point | coordinate | length | - | - |
| `y_end_point_clamping_space` | Clamping space within y end point | coordinate | length | - | - |
| `z_end_point_clamping_space` | Clamping space within z end point | coordinate | length | - | - |
| `permissible_conductor_types` | Whole-number setting for permissible conductor types | integer | - | - | - |
| `wire_termination_processing_part_number` | Part number within wire termination processing | text | - | - | - |
| `wire_termination_processing` | Whole-number setting for wire termination processing | integer | - | - | - |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-097 Address records `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `address` (22 source attributes, 22 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `record_type` | Whole-number setting for record type | integer | - | - | - |
| `short_name` | Free-form entry for short name | text | - | - | - |
| `e_mail` | Free-form entry for e-mail | text | - | - | - |
| `fax` | Free-form entry for fax | text | - | - | - |
| `last_editor_modification_date_address` | Free-form entry for last editor / Modification date (address) | text | - | - | computed |
| `full_name` | Free-form entry for full name | text | - | - | - |
| `name_1` | Free-form entry for name 1 | text | - | - | - |
| `name_2` | Free-form entry for name 2 | text | - | - | - |
| `name_3` | Free-form entry for name 3 | text | - | - | - |
| `description_address` | Language-dependent wording for description (address) | ml_text | - | - | - |
| `customer_number` | Free-form entry for customer number | text | - | - | - |
| `phone` | Free-form entry for phone | text | - | - | - |
| `p_o_box` | Free-form entry for p.O. box | text | - | - | - |
| `country` | Free-form entry for country | text | - | - | - |
| `street` | Free-form entry for street | text | - | - | - |
| `title` | Free-form entry for title | text | - | - | - |
| `city` | Free-form entry for city | text | - | - | - |
| `zip_code_p_o_box` | Free-form entry for zip code (P.O. box) | text | - | - | - |
| `zip_code_city` | Free-form entry for zip code (City) | text | - | - | - |
| `last_editor` | Free-form entry for last editor | text | - | - | computed |
| `creation_date_utc` | Point in time for creation date (UTC) | datetime | - | - | computed |
| `modification_date_utc` | Point in time for modification date (UTC) | datetime | - | - | computed |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-098 Property definitions `[core]`
**Shall:** Seized Schematic shall provide the following properties on the exchange element `property-definition` (12 source attributes, 12 keys), written as XML attributes of the same name.
**Details:**
| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `identifying_name` | Free-form entry for identifying name | text | - | - | - |
| `category` | Whole-number setting for category | integer | - | - | - |
| `data_type` | Whole-number setting for data type | integer | - | - | - |
| `si_unit_group` | Whole-number setting for SI unit group | integer | - | - | - |
| `si_unit` | Whole-number setting for SI unit | integer | - | - | - |
| `description` | Language-dependent wording for description | ml_text | - | - | - |
| `displayed_name` | Language-dependent wording for displayed name | ml_text | - | - | - |
| `assignments` | Entry for assignments | text_list | - | - | - |
| `input_aid` | Whole-number setting for input aid | integer | - | - | - |
| `default_value_for_selection_list` | Entry for default value for selection list | ml_text_list | - | - | - |
| `do_not_use_anymore` | Yes/no indicator: do not use anymore | boolean | - | - | - |
| `translate_property_value` | Yes/no indicator: translate property value | boolean | - | - | - |
**Acceptance:** Each key round-trips through export and import on the named element.
### FDEF-099 Unit groups and units `[core]`
**Shall:** Seized Schematic shall support the following unit groups for quantity properties. Each group has one base unit in which values are stored; other units of the group are converted on input and display. Localised spellings (Cyrillic and German variants of the same symbols) shall be accepted on import and mapped to the listed symbol. Pseudo-units resolve at run time to a unit chosen in user or project settings.
**Details:**
| unit group | key | base unit | units |
|---|---|---|---|
| Basic unit | basic_unit | (basic) | (dimensionless basic unit) |
| Length | length | m | `µm`, `mm`, `cm`, `dm`, `m`, `Meter`, `km`, `mile`, `mil`, `In`, `in`, `Inch`, `inch`, `Zoll`, `"`, `ft`, `feet`, `foot`, `yd`, `yard`; plus pseudo-units: user display unit (from user settings), project unit for cable connections, project unit for electrical connections, project unit for hydraulic connections, project unit for pneumatic connections, project unit for cooling connections, project unit for lubrication connections, project unit for process connections |
| Mass | mass | kg | `µg`, `mg`, `g`, `Pfund`, `kg`, `Ztr`, `dz`, `t`, `oz`, `lb`, `lbs`, `Karat`, `tn.sh`; plus pseudo-units: user display unit (from user settings) |
| Time | time | s | `µs`, `ms`, `s`, `min`, `h`, `d` |
| Frequency | frequency | Hz | `Hz`, `kHz`, `MHz`, `GHz` |
| Amperage | amperage | A | `µA`, `mA`, `A`, `kA`, `MA` |
| Voltage | voltage | V | `µV`, `mV`, `V`, `kV`, `MV` |
| Electrical resistance | electrical_resistance | Ω | `µΩ`, `mΩ`, `Ω`, `kΩ`, `MΩ`, `GΩ`, `S` |
| Power | power | W | `µW`, `mW`, `W`, `kW`, `MW`, `GW`, `hp`, `PS`, `kJ/h`, `kJ/min`, `kJ/s`, `BTU/h`, `BTU/min`, `BTU/s`, `V*A` |
| Temperature | temperature | K | `K`, `°C`, `°Ra`, `°Re`, `°F` |
| Pressure | pressure | Pa | `µPa`, `mPa`, `Pa`, `hPa`, `kPa`, `MPa`, `mbar`, `Millibar`, `bar`, `Torr`, `psi` |
| Work | work | J | `µJ`, `mJ`, `J`, `kJ`, `MJ`, `GJ`, `Cal`, `Nm`, `Ws`, `kWs`, `Wh`, `kWmin`, `kWh` |
| Substance quantity | substance_quantity | mol | `µmol`, `mmol`, `mol`, `kmol`, `Mmol` |
| Luminous intensity | luminous_intensity | cd | `µcd`, `mcd`, `cd`, `kcd`, `Mcd` |
| Area | area | m² | `µm²`, `qmm`, `mm²`, `cm²`, `dm²`, `m²`, `a`, `ha`, `km²`, `In²`, `in²`, `ft²`, `yd²`, `cmil`, `kcmil`, `MCM`, `mile²`, `qm` |
| Volume | volume | l | `ml`, `l`, `hl`, `m³`, `mm³`, `cm³`, `cl`, `dl`, `dm³`, `in³`, `ft³`, `yd³`, `fl.oz`, `pt`, `gal` |
| Angle | angle | ° | `°`, `rad` |
| Mass per length | mass_per_length | g/m | `g/km`, `g/m`, `g/mm`, `kg/m`, `kg/km`, `lb/in`, `lb/ft`, `lb/yd`, `oz/in`, `oz/ft`, `oz/yd` |
| Flow rate | flow_rate | l/s | `l/h`, `l/min`, `l/s`, `mm³/h`, `mm³/min`, `mm³/s`, `ml/h`, `ml/min`, `ml/s`, `cm³/h`, `cm³/min`, `cm³/s`, `cl/h`, `cl/min`, `cl/s`, `dl/h`, `dl/min`, `dl/s`, `dm³/h`, `dm³/min`, `dm³/s`, `hl/h`, `hl/min`, `hl/s`, `m³/h`, `m³/min`, `m³/s`, `in³/h`, `in³/min`, `in³/s`, `ft³/h`, `ft³/min`, `ft³/s`, `yd³/h`, `yd³/min`, `yd³/s`, `fl.oz/h`, `fl.oz/min`, `fl.oz/s`, `pt/h`, `pt/min`, `pt/s`, `gal/h`, `gal/min`, `gal/s` |
| Mass flow | mass_flow | kg/s | `kg/h`, `kg/min`, `kg/s`, `t/h`, `t/min`, `t/s`, `tn.sh/h`, `tn.sh/min`, `tn.sh/s`, `lb/h`, `lb/min`, `lb/s`, `oz/h`, `oz/min`, `oz/s`, `g/min` |
| File size | file_size | Byte | `Byte`, `KB`, `MB`, `GB`, `TB` |
| Data transfer rate | data_transfer_rate | bps | `bps`, `Kbps`, `Mbps`, `Gbps`, `Tbps` |
| Quantity | quantity | Stück | `Stück`, `stk.`, `pc.` |
| Electrical conductivity | electrical_conductivity | S/m | `MS/m`, `S/m`, `S/cm`, `S/in` |
| Temperature coefficient | temperature_coefficient | 1/K | `1/K` |
| Rated speed | rated_speed | U/min | `U/min`, `U/sek`, `rpm`, `rps`, `/min`, `/s`, `/h` |
| Mass per volume | mass_per_volume | kg/m³ | `kg/m³`, `g/m³`, `mg/m³` |
| Speed | speed | m/s | `m/s`, `km/h`, `mph`, `kn`, `ft/s` |
| Dynamic viscosity | dynamic_viscosity | Pa*s | `Pa*s`, `kg/m*s` |
| Electrical capacity | electrical_capacity | F | `F`, `mF`, `µF`, `nF` |
| Sound pressure | sound_pressure | dB | `dB`, `dB(A)` |
| Emission | emission | g/kWh | `g/kWh`, `kg/kWh`, `mg/kWh`, `kg/TJ` |
| Inertia moment | inertia_moment | kg*m² | `kg*m²` |
| Thermal conductivity | thermal_conductivity | W/K | `W/K` |
| Percentage | percentage | % | `%` |
| Standard flow rate | standard_flow_rate | ln/s | `ln/s`, `ln/min`, `mln/min` |
| Relative humidity | relative_humidity | %RH | `%RH` |
| Inductance | inductance | H | `H`, `mH`, `µH`, `nH` |
| Inductance per length | inductance_per_length | H/m | `H/m` |
**Acceptance:** Entering a value in any listed unit converts to the group's base unit and back to the same symbol on display.
### FDEF-100 Generic product group (top level) `[core]`
**Shall:** Seized Schematic shall classify every part by a generic product group naming its engineering discipline, using this fixed selection list. The value `undefined` means the part is not yet classified and permits any product group.
**Details:**
| key | display value |
|---|---|
| `undefined` | Undefined |
| `electrical_engineering` | Electrical engineering |
| `fluid_power` | Fluid power |
| `mechanics` | Mechanics |
| `process_engineering` | Process engineering |
**Acceptance:** A part can carry exactly one of the five values; changing it re-validates the product group.
### FDEF-101 Product group list `[core]`
**Shall:** Seized Schematic shall provide the following 120 product groups as the middle classification level of a part. Several groups exist per discipline in a fluid or process flavour (marked in parentheses) and share the plain engineering name with the electrical flavour.
**Details:**
| key | display value |
|---|---|
| `undefined` | Undefined |
| `general` | General |
| `relays_contactors` | Relays, contactors |
| `terminals` | Terminals |
| `plugs` | Plugs |
| `converter` | Converter |
| `protection_devices` | Protection devices |
| `semiconductors` | Semiconductors |
| `signal_devices` | Signal devices |
| `motors` | Motors |
| `measuring_instruments_test_devices` | Measuring instruments, test devices |
| `resistors` | Resistors |
| `sensor_switch_and_pushbutton` | Sensor, switch, and pushbutton |
| `transformers` | Transformers |
| `modulators` | Modulators |
| `electrically_operated_mechanical_devices` | Electrically-operated mechanical devices |
| `electrical_engineering_special_items` | Electrical engineering - special items |
| `miscellaneous` | Miscellaneous |
| `capacitors` | Capacitors |
| `logic_items` | Logic items |
| `voltage_source_and_generator` | Voltage source and generator |
| `inductors` | Inductors |
| `amplifiers_controllers` | Amplifiers, controllers |
| `power_switchgear` | Power switchgear |
| `terminators_filters` | Terminators, filters |
| `transmission_paths` | Transmission paths |
| `plc` | PLC |
| `cables` | Cables |
| `power_units_and_plants` | Power units and plants |
| `actuators_general` | Actuators, general |
| `fluid_motor` | Fluid motor |
| `filters_fluid` | Filters (fluid) |
| `fluid_control_terminal` | Fluid Control Terminal |
| `couplings_fluid` | Couplings (fluid) |
| `connections_fluid` | Connections (fluid) |
| `measuring_connection_points` | Measuring connection points |
| `measuring_instruments` | Measuring instruments |
| `pumps_fluid` | Pumps (fluid) |
| `sensors` | Sensors |
| `fluid_power_special_items` | Fluid power - special items |
| `accumulators` | Accumulators |
| `valves_fluid` | Valves (fluid) |
| `heat_exchangers_fluid` | Heat exchangers (fluid) |
| `accessories_fluid` | Accessories (fluid) |
| `sub_plates` | Sub-plates |
| `housings` | Housings |
| `housing_accessories_external_extension` | Housing accessories, external extension |
| `housing_accessories_internal_extension` | Housing accessories, internal extension |
| `lock_systems` | Lock systems |
| `cable_ducts` | Cable ducts |
| `busbars` | Busbars |
| `enclosure` | Enclosure |
| `extraction_hood` | Extraction hood |
| `electrolysis_cell` | Electrolysis cell |
| `suspension` | Suspension |
| `chimney` | Chimney |
| `engine` | Engine |
| `shut_off_control_valve` | Shut-off control valve |
| `three_way_control_valve` | Three-way control valve |
| `check_control_valve` | Check control valve |
| `container` | Container |
| `container_connection_point` | Container connection point |
| `separators_process_engineering` | Separators (process engineering) |
| `filters_process_engineering` | Filters (process engineering) |
| `strainer` | Strainer |
| `conveyor` | Conveyor |
| `lifter` | Lifter |
| `transporter` | Transporter |
| `container_sheath` | Container sheath |
| `container_pipe_coil` | Container pipe coil |
| `steam_boiler` | Steam boiler |
| `cooler` | Cooler |
| `furnace` | Furnace |
| `dryer` | Dryer |
| `evaporator` | Evaporator |
| `heat_exchangers_process_engineering` | Heat exchangers (process engineering) |
| `kneader` | Kneader |
| `mixer` | Mixer |
| `stirrer` | Stirrer |
| `compressor` | Compressor |
| `pumps_process_engineering` | Pumps (process engineering) |
| `vacuum_pump` | Vacuum pump |
| `ventilator` | Ventilator |
| `piping_part` | Piping part |
| `centrifuge` | Centrifuge |
| `measurement_system` | Measurement system |
| `scale` | Scale |
| `former` | Former |
| `sifter` | Sifter |
| `sorter` | Sorter |
| `crusher` | Crusher |
| `metering_hopper` | Metering hopper |
| `field_distribution_device` | Field distribution device |
| `connections` | Connections |
| `mounting_panels` | Mounting panels |
| `heating` | Heating |
| `light` | Light |
| `heater_fluid` | Heater (fluid) |
| `cylinders` | Cylinders |
| `brake_fluid` | Brake (fluid) |
| `rectifier` | Rectifier |
| `brake` | Brake |
| `couplings` | Couplings |
| `valves` | Valves |
| `pressure_intensifiers` | Pressure intensifiers |
| `separators_fluid` | Separators (fluid) |
| `connection_splicers_line_connectors_process_engineering` | Connection splicers / line connectors (process engineering) |
| `accessories_process_engineering` | Accessories (process engineering) |
| `signal_devices_process_engineering` | Signal devices (process engineering) |
| `user_defined_rail` | User-defined rail |
| `19_inch_module_technology` | 19-inch module technology |
| `routing_path_topology` | Routing path (topology) |
| `routing_point_topology` | Routing point (topology) |
| `connections_process_engineering` | Connections (process engineering) |
| `routing_accessories` | Routing accessories |
| `hook_up` | Hook-up |
| `lines_conduits_process_engineering` | Lines / conduits (process engineering) |
| `lines_conduits_fluid` | Lines / conduits (fluid) |
| `connection_splicer_line_connector` | Connection splicer / line connector |
| `connection_splicers_line_connectors_fluid` | Connection splicers / line connectors (fluid) |
**Acceptance:** All listed product groups are selectable where the discipline rules in the compatibility requirement allow them.
### FDEF-102 Product subgroup list `[core]`
**Shall:** Seized Schematic shall provide the following 190 product subgroups as the finest classification level of a part.
**Details:**
| key | display value |
|---|---|
| `undefined` | Undefined |
| `general` | General |
| `contactors` | Contactors |
| `auxiliary_block` | Auxiliary block |
| `terminal` | Terminal |
| `mounting_rail` | Mounting rail |
| `end_clamp` | End clamp |
| `terminal_label` | Terminal label |
| `other_labels` | Other labels |
| `strip_label` | Strip label |
| `cross_connector` | Cross-connector |
| `rails` | Rails |
| `cover` | Cover |
| `terminator` | Terminator |
| `partition` | Partition |
| `plug_housing` | Plug housing |
| `plug_accessories` | Plug accessories |
| `tools` | Tools |
| `test_accessories` | Test accessories |
| `part_source` | Part (source) |
| `part_target` | Part (target) |
| `high_pressure_systems` | High-pressure systems |
| `high_pressure_tanks` | High-pressure tanks |
| `hydraulic_tanks` | Hydraulic tanks |
| `complete_power_units` | Complete power units |
| `cooling_units` | Cooling units |
| `enclosure_cooling_devices` | Enclosure cooling devices |
| `screw_spindle_compressors` | Screw spindle compressors |
| `scroll_compressors` | Scroll compressors |
| `heat_exchangers` | Heat exchangers |
| `central_lubrication_power_units` | Central lubrication power units |
| `sub_plates` | Sub-plates |
| `cover_plates` | Cover plates |
| `adapter_plates` | Adapter plates |
| `block_ball_valves` | Block ball valves |
| `flanges` | Flanges |
| `ball_valves` | Ball valves |
| `reducing_plates` | Reducing plates |
| `serial_sub_plates` | Serial sub-plates |
| `control_blocks` | Control blocks |
| `intermediate_plates` | Intermediate plates |
| `hydraulic_motors` | Hydraulic motors |
| `swivel_drives` | Swivel drives |
| `cylinders` | Cylinders |
| `ventilation_filters` | Ventilation filters |
| `duplex_switch_filters` | Duplex switch filters |
| `compressed_air_filters` | Compressed air filters |
| `single_stage_filters` | Single-stage filters |
| `line_filters` | Line filters |
| `line_return_filters` | Line return filters |
| `return_flushing_filters_all_autom` | Return flushing filters, all-autom. |
| `coupling_motor_pumps` | Coupling motor pumps |
| `measuring_couplings` | Measuring couplings |
| `locking_couplings` | Locking couplings |
| `tubes_fluid` | Tubes (fluid) |
| `miscellaneous` | Miscellaneous |
| `pressure_gauges` | Pressure gauges |
| `thermometer` | Thermometer |
| `compressors` | Compressors |
| `fixed_displacement_pumps` | Fixed displacement pumps |
| `centrifugal_pumps` | Centrifugal pumps |
| `screw_pumps` | Screw pumps |
| `variable_displacement_pumps` | Variable displacement pumps |
| `pressure_switches` | Pressure switches |
| `level_switches` | Level switches |
| `sensors_pressure_gauges` | Sensors - pressure gauges |
| `proximity_switches_fluid` | Proximity switches (fluid) |
| `flow_monitors` | Flow monitors |
| `temperature_sensors` | Temperature sensors |
| `shut_off_accumulators` | Shut-off accumulators |
| `pressure_accumulators` | Pressure accumulators |
| `piston_type_accumulators` | Piston-type accumulators |
| `safety_accumulators` | Safety accumulators |
| `accumulator_blocks` | Accumulator blocks |
| `pressure_intensifiers` | Pressure intensifiers |
| `pressure_valves` | Pressure valves |
| `exhaust_valves` | Exhaust valves |
| `piston_distributors` | Piston distributors |
| `ball_valve_pneumatic` | Ball valve pneumatic |
| `pressure_gauge_protection_valves` | Pressure gauge protection valves |
| `pressure_gauge_selector_switches` | Pressure gauge selector switches |
| `progressive_feeders` | Progressive feeders |
| `non_return_valves` | Non-return valves |
| `isolating_valves` | Isolating valves |
| `flow_control_valves` | Flow control valves |
| `flow_dividing_valves` | Flow dividing valves |
| `thermostat_valves` | Thermostat valves |
| `directional_control_valves_coaxial` | Directional control valves, coaxial |
| `directional_control_valves` | Directional control valves |
| `couplings_fluid` | Couplings (fluid) |
| `pump_brackets` | Pump brackets |
| `silencers_fluid` | Silencers (fluid) |
| `tanks_fluid` | Tanks (fluid) |
| `screw_connections` | Screw connections |
| `water_traps` | Water traps |
| `drawings_box` | Drawings box |
| `door` | Door |
| `rear_side_panel` | Rear / side panel |
| `top_cover` | Top cover |
| `floor` | Floor |
| `base` | Base |
| `mounting_panels` | Mounting panels |
| `accessories` | Accessories |
| `cable_clamp_rails` | Cable clamp rails |
| `mounting_rail_mechanics` | Mounting rail (mechanics) |
| `support_rails` | Support rails |
| `c_horizontal_rails` | C horizontal rails |
| `system` | System |
| `support` | Support |
| `adapter` | Adapter |
| `component` | Component |
| `body` | Body |
| `plc_input_card_analog` | PLC input card analog |
| `plc_input_card_digital` | PLC input card digital |
| `plc_output_card_analog` | PLC output card analog |
| `plc_output_card_digital` | PLC output card digital |
| `tanks_process_engineering` | Tanks (process engineering) |
| `bunker` | Bunker |
| `silo` | Silo |
| `column` | Column |
| `reactor` | Reactor |
| `shut_off_control_valve` | Shut-off control valve |
| `shut_off_valve` | Shut-off valve |
| `shut_off_flap` | Shut-off flap |
| `check_control_valve` | Check control valve |
| `non_return_valve` | Non-return valve |
| `check_flap` | Check flap |
| `three_way_control_valve` | Three-way control valve |
| `three_way_valve` | Three-way valve |
| `three_way_flap` | Three-way flap |
| `throttle_plate` | Throttle plate |
| `dummy_plate` | Dummy plate |
| `funnel` | Funnel |
| `outlet` | Outlet |
| `silencers_process_engineering` | Silencers (process engineering) |
| `sight_glass` | Sight glass |
| `mixing_nozzle` | Mixing nozzle |
| `dirt_trap` | Dirt trap |
| `condensate_drain` | Condensate drain |
| `flange_pair` | Flange pair |
| `reducer` | Reducer |
| `couplings_process_engineering` | Couplings (process engineering) |
| `siphon` | Siphon |
| `press` | Press |
| `prefabricated` | Prefabricated |
| `display_device` | Display device |
| `signal_lamp` | Signal lamp |
| `data_recorder` | Data recorder |
| `signal_device_acoustic` | Signal device, acoustic |
| `ground_fault_voltage_circuit_breaker` | Ground fault voltage circuit-breaker |
| `ground_fault_current_circuit_breaker` | Ground fault current circuit breaker |
| `motor_protection_circuit_breaker` | Motor protection circuit breaker |
| `safety_fuse` | Safety fuse |
| `safety_switch` | Safety switch |
| `circuit_breaker` | Circuit breaker |
| `signal_device_acoustic_fluid` | Signal device, acoustic (fluid) |
| `signal_device_optical` | Signal device, optical |
| `data_recorders_fluid` | Data recorders (fluid) |
| `logic_item` | Logic item |
| `controller` | Controller |
| `valve_distributor` | Valve / distributor |
| `overload` | Overload |
| `analog_sensor` | Analog sensor |
| `digital_sensor_general` | Digital sensor, general |
| `limit_switch` | Limit switch |
| `level_detector` | Level detector |
| `light_barrier` | Light barrier |
| `proximity_switches` | Proximity switches |
| `switch_pushbutton` | Switch / pushbutton |
| `generator` | Generator |
| `voltage_source` | Voltage source |
| `busbar_cover` | Busbar cover |
| `pivoting_frame` | Pivoting frame |
| `mounting_chassis` | Mounting chassis |
| `punched_rail` | Punched rail |
| `male_insert` | Male insert |
| `female_insert` | Female insert |
| `pipes_fluid` | Pipes (fluid) |
| `switching_lock` | Switching lock |
| `switching_jumper` | Switching jumper |
| `attachment_nut` | Attachment nut |
| `rail` | Rail |
| `tubes_process_engineering` | Tubes (process engineering) |
| `pipes_process_engineering` | Pipes (process engineering) |
| `cable_tubing_clamp` | Cable / tubing clamp |
| `cable_tubing_tie` | Cable / tubing tie |
| `cable_tubing_protection` | Cable / tubing protection |
| `ribbon_cable` | Ribbon cable |
| `crimp_contact` | Crimp contact |
| `contact_insert` | Contact insert |
**Acceptance:** All listed subgroups are selectable where the compatibility requirement allows them.
### FDEF-103 Product classification compatibility `[core]`
**Shall:** Seized Schematic shall accept a part classification only if the triple (generic product group, product group, product subgroup) appears in the lists below, and shall filter the subgroup choice by the chosen product group and the group choice by the chosen discipline. Subgroup `undefined` is allowed with every group that lists it.
**Details:**

#### Generic group `electrical_engineering` - 38 groups, 145 combinations

| product group | count | allowed subgroups |
|---|---|---|
| `undefined` | 1 | `undefined` |
| `general` | 2 | `undefined`, `general` |
| `relays_contactors` | 4 | `undefined`, `general`, `contactors`, `auxiliary_block` |
| `terminals` | 20 | `undefined`, `general`, `terminal`, `mounting_rail`, `end_clamp`, `terminal_label`, `other_labels`, `strip_label`, `cross_connector`, `rails`, `cover`, `terminator`, `partition`, `plug_housing`, `plug_accessories`, `tools`, `test_accessories`, `switching_lock`, `switching_jumper`, `attachment_nut` |
| `plugs` | 24 | `undefined`, `general`, `terminal`, `mounting_rail`, `end_clamp`, `terminal_label`, `other_labels`, `strip_label`, `cross_connector`, `rails`, `cover`, `terminator`, `partition`, `plug_housing`, `plug_accessories`, `tools`, `test_accessories`, `male_insert`, `female_insert`, `switching_lock`, `switching_jumper`, `attachment_nut`, `crimp_contact`, `contact_insert` |
| `converter` | 2 | `undefined`, `general` |
| `protection_devices` | 9 | `undefined`, `general`, `ground_fault_voltage_circuit_breaker`, `ground_fault_current_circuit_breaker`, `motor_protection_circuit_breaker`, `safety_fuse`, `safety_switch`, `circuit_breaker`, `overload` |
| `semiconductors` | 2 | `undefined`, `general` |
| `signal_devices` | 6 | `undefined`, `general`, `display_device`, `signal_lamp`, `data_recorder`, `signal_device_acoustic` |
| `motors` | 2 | `undefined`, `general` |
| `measuring_instruments_test_devices` | 2 | `undefined`, `general` |
| `resistors` | 2 | `undefined`, `general` |
| `sensor_switch_and_pushbutton` | 9 | `undefined`, `general`, `analog_sensor`, `digital_sensor_general`, `limit_switch`, `level_detector`, `light_barrier`, `proximity_switches`, `switch_pushbutton` |
| `transformers` | 2 | `undefined`, `general` |
| `modulators` | 2 | `undefined`, `general` |
| `electrically_operated_mechanical_devices` | 2 | `undefined`, `general` |
| `electrical_engineering_special_items` | 2 | `undefined`, `general` |
| `miscellaneous` | 2 | `undefined`, `general` |
| `capacitors` | 2 | `undefined`, `general` |
| `logic_items` | 2 | `undefined`, `general` |
| `voltage_source_and_generator` | 4 | `undefined`, `general`, `generator`, `voltage_source` |
| `inductors` | 2 | `undefined`, `general` |
| `amplifiers_controllers` | 2 | `undefined`, `general` |
| `power_switchgear` | 2 | `undefined`, `general` |
| `terminators_filters` | 2 | `undefined`, `general` |
| `transmission_paths` | 2 | `undefined`, `general` |
| `plc` | 6 | `undefined`, `general`, `plc_input_card_analog`, `plc_input_card_digital`, `plc_output_card_analog`, `plc_output_card_digital` |
| `cables` | 6 | `undefined`, `general`, `part_source`, `part_target`, `prefabricated`, `ribbon_cable` |
| `field_distribution_device` | 2 | `undefined`, `general` |
| `connections` | 2 | `undefined`, `general` |
| `mounting_panels` | 2 | `undefined`, `general` |
| `heating` | 2 | `undefined`, `general` |
| `light` | 2 | `undefined`, `general` |
| `rectifier` | 2 | `undefined`, `general` |
| `brake` | 2 | `undefined`, `general` |
| `couplings` | 2 | `undefined`, `general` |
| `valves` | 2 | `undefined`, `general` |
| `connection_splicer_line_connector` | 2 | `undefined`, `general` |

#### Generic group `fluid_power` - 29 groups, 131 combinations

| product group | count | allowed subgroups |
|---|---|---|
| `undefined` | 1 | `undefined` |
| `general` | 2 | `undefined`, `general` |
| `miscellaneous` | 2 | `undefined`, `general` |
| `plc` | 6 | `undefined`, `general`, `plc_input_card_analog`, `plc_input_card_digital`, `plc_output_card_analog`, `plc_output_card_digital` |
| `power_units_and_plants` | 11 | `undefined`, `high_pressure_systems`, `high_pressure_tanks`, `hydraulic_tanks`, `complete_power_units`, `cooling_units`, `enclosure_cooling_devices`, `screw_spindle_compressors`, `scroll_compressors`, `heat_exchangers`, `central_lubrication_power_units` |
| `actuators_general` | 4 | `undefined`, `hydraulic_motors`, `swivel_drives`, `cylinders` |
| `fluid_motor` | 2 | `undefined`, `general` |
| `filters_fluid` | 8 | `undefined`, `ventilation_filters`, `duplex_switch_filters`, `compressed_air_filters`, `single_stage_filters`, `line_filters`, `line_return_filters`, `return_flushing_filters_all_autom` |
| `fluid_control_terminal` | 2 | `undefined`, `general` |
| `couplings_fluid` | 4 | `undefined`, `coupling_motor_pumps`, `measuring_couplings`, `locking_couplings` |
| `connections_fluid` | 4 | `undefined`, `general`, `tubes_fluid`, `pipes_fluid` |
| `measuring_connection_points` | 2 | `undefined`, `general` |
| `measuring_instruments` | 3 | `undefined`, `pressure_gauges`, `thermometer` |
| `pumps_fluid` | 6 | `undefined`, `compressors`, `fixed_displacement_pumps`, `centrifugal_pumps`, `screw_pumps`, `variable_displacement_pumps` |
| `sensors` | 7 | `undefined`, `pressure_switches`, `level_switches`, `sensors_pressure_gauges`, `proximity_switches_fluid`, `flow_monitors`, `temperature_sensors` |
| `fluid_power_special_items` | 2 | `undefined`, `general` |
| `accumulators` | 6 | `undefined`, `shut_off_accumulators`, `pressure_accumulators`, `piston_type_accumulators`, `safety_accumulators`, `accumulator_blocks` |
| `valves_fluid` | 19 | `undefined`, `pressure_intensifiers`, `pressure_valves`, `exhaust_valves`, `piston_distributors`, `ball_valve_pneumatic`, `pressure_gauge_protection_valves`, `pressure_gauge_selector_switches`, `progressive_feeders`, `non_return_valves`, `isolating_valves`, `flow_control_valves`, `flow_dividing_valves`, `thermostat_valves`, `directional_control_valves_coaxial`, `directional_control_valves`, `logic_item`, `controller`, `valve_distributor` |
| `heat_exchangers_fluid` | 2 | `undefined`, `general` |
| `accessories_fluid` | 9 | `undefined`, `miscellaneous`, `couplings_fluid`, `pump_brackets`, `silencers_fluid`, `tanks_fluid`, `screw_connections`, `water_traps`, `drawings_box` |
| `sub_plates` | 11 | `undefined`, `sub_plates`, `cover_plates`, `adapter_plates`, `block_ball_valves`, `flanges`, `ball_valves`, `reducing_plates`, `serial_sub_plates`, `control_blocks`, `intermediate_plates` |
| `heater_fluid` | 2 | `undefined`, `general` |
| `cylinders` | 2 | `undefined`, `general` |
| `brake_fluid` | 2 | `undefined`, `general` |
| `pressure_intensifiers` | 2 | `undefined`, `general` |
| `separators_fluid` | 2 | `undefined`, `general` |
| `signal_devices_process_engineering` | 4 | `undefined`, `signal_device_acoustic_fluid`, `signal_device_optical`, `data_recorders_fluid` |
| `lines_conduits_fluid` | 2 | `undefined`, `general` |
| `connection_splicers_line_connectors_fluid` | 2 | `undefined`, `general` |

#### Generic group `mechanics` - 15 groups, 56 combinations

| product group | count | allowed subgroups |
|---|---|---|
| `undefined` | 1 | `undefined` |
| `general` | 2 | `undefined`, `general` |
| `housings` | 9 | `undefined`, `general`, `door`, `rear_side_panel`, `top_cover`, `floor`, `base`, `mounting_panels`, `accessories` |
| `housing_accessories_external_extension` | 2 | `undefined`, `general` |
| `housing_accessories_internal_extension` | 8 | `undefined`, `general`, `cable_clamp_rails`, `mounting_rail_mechanics`, `support_rails`, `c_horizontal_rails`, `mounting_chassis`, `punched_rail` |
| `lock_systems` | 2 | `undefined`, `general` |
| `cable_ducts` | 2 | `undefined`, `general` |
| `busbars` | 7 | `undefined`, `general`, `system`, `support`, `adapter`, `busbar_cover`, `rail` |
| `enclosure` | 4 | `undefined`, `general`, `component`, `body` |
| `user_defined_rail` | 2 | `undefined`, `general` |
| `19_inch_module_technology` | 3 | `undefined`, `general`, `pivoting_frame` |
| `routing_path_topology` | 3 | `undefined`, `general`, `accessories` |
| `routing_point_topology` | 3 | `undefined`, `general`, `accessories` |
| `routing_accessories` | 5 | `undefined`, `general`, `cable_tubing_clamp`, `cable_tubing_tie`, `cable_tubing_protection` |
| `hook_up` | 3 | `undefined`, `general`, `accessories` |

#### Generic group `process_engineering` - 47 groups, 123 combinations

| product group | count | allowed subgroups |
|---|---|---|
| `undefined` | 1 | `undefined` |
| `general` | 2 | `undefined`, `general` |
| `miscellaneous` | 2 | `undefined`, `general` |
| `extraction_hood` | 2 | `undefined`, `general` |
| `electrolysis_cell` | 2 | `undefined`, `general` |
| `suspension` | 2 | `undefined`, `general` |
| `chimney` | 2 | `undefined`, `general` |
| `engine` | 2 | `undefined`, `general` |
| `shut_off_control_valve` | 5 | `undefined`, `general`, `shut_off_control_valve`, `shut_off_valve`, `shut_off_flap` |
| `three_way_control_valve` | 5 | `undefined`, `general`, `three_way_control_valve`, `three_way_valve`, `three_way_flap` |
| `check_control_valve` | 5 | `undefined`, `general`, `check_control_valve`, `non_return_valve`, `check_flap` |
| `container` | 7 | `undefined`, `general`, `tanks_process_engineering`, `bunker`, `silo`, `column`, `reactor` |
| `container_connection_point` | 2 | `undefined`, `general` |
| `separators_process_engineering` | 2 | `undefined`, `general` |
| `filters_process_engineering` | 2 | `undefined`, `general` |
| `strainer` | 2 | `undefined`, `general` |
| `conveyor` | 2 | `undefined`, `general` |
| `lifter` | 2 | `undefined`, `general` |
| `transporter` | 2 | `undefined`, `general` |
| `container_sheath` | 2 | `undefined`, `general` |
| `container_pipe_coil` | 2 | `undefined`, `general` |
| `steam_boiler` | 2 | `undefined`, `general` |
| `cooler` | 2 | `undefined`, `general` |
| `furnace` | 2 | `undefined`, `general` |
| `dryer` | 2 | `undefined`, `general` |
| `evaporator` | 2 | `undefined`, `general` |
| `heat_exchangers_process_engineering` | 2 | `undefined`, `general` |
| `kneader` | 2 | `undefined`, `general` |
| `mixer` | 2 | `undefined`, `general` |
| `stirrer` | 2 | `undefined`, `general` |
| `compressor` | 2 | `undefined`, `general` |
| `pumps_process_engineering` | 2 | `undefined`, `general` |
| `vacuum_pump` | 2 | `undefined`, `general` |
| `ventilator` | 2 | `undefined`, `general` |
| `piping_part` | 15 | `undefined`, `general`, `throttle_plate`, `dummy_plate`, `funnel`, `outlet`, `silencers_process_engineering`, `sight_glass`, `mixing_nozzle`, `dirt_trap`, `condensate_drain`, `flange_pair`, `reducer`, `couplings_process_engineering`, `siphon` |
| `centrifuge` | 2 | `undefined`, `general` |
| `measurement_system` | 2 | `undefined`, `general` |
| `scale` | 2 | `undefined`, `general` |
| `former` | 3 | `undefined`, `general`, `press` |
| `sifter` | 2 | `undefined`, `general` |
| `sorter` | 2 | `undefined`, `general` |
| `crusher` | 2 | `undefined`, `general` |
| `metering_hopper` | 2 | `undefined`, `general` |
| `connection_splicers_line_connectors_process_engineering` | 2 | `undefined`, `general` |
| `accessories_process_engineering` | 2 | `undefined`, `general` |
| `connections_process_engineering` | 4 | `undefined`, `general`, `tubes_process_engineering`, `pipes_process_engineering` |
| `lines_conduits_process_engineering` | 2 | `undefined`, `general` |

Generic group `undefined` permits all 120 product groups; for each of them the allowed subgroups are exactly the union of the allowed subgroups the same product group has under the four disciplines (436 combinations in total). The groups `undefined`, `general`, `miscellaneous` and `plc` occur under more than one discipline, each with its own subgroup list shown above.
**Acceptance:** Selecting an unlisted triple is rejected on entry and on import with a clear message; selecting a group narrows the subgroup list to the listed ones.
