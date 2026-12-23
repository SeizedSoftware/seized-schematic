# Numbering of Connections and Devices

## Overview
This area covers every mechanism that gives names to things in a schematic project: designations for connections (wires, nets, potentials), device tags (DT) for devices, and the lists of connection point designations and identifiers that feed those names. Names can be produced automatically (online while placing objects, or offline as a batch run over a chosen range) and can always be overridden by hand. Numbering is driven by user-defined, project-specific schemes consisting of format groups made of format elements (properties, counters, separators, page/column/row, identifiers). A third family numbers devices, terminals and pins from the data of the PLC connection point they are wired to. The results feed the schematic display, lists, forms, labels and cross-references handled by other areas.

## Concepts and data model

**Terminology.** DT = device tag (the name of a device; a "displayed DT" is the visible part, a "full DT" includes structure identifiers). A "function" is one placed or unplaced element of a device; a device has one main function and zero or more auxiliary functions. "Connection definition point" (CDP) is a marker symbol placed on a connection section that can carry the connection designation and optionally other properties.

| Entity | Key attributes | Notes |
|---|---|---|
| Connection numbering scheme | name, filter settings, placement settings, up to 20 format groups, net extension list, display settings | Stored per project; selectable in every connection-numbering command; creatable, renamed, deleted, imported/exported like other schemes. |
| Format group (connection) | connection group, extent, ordered list of format elements, three "overwrite" flags (terminal, interruption point, bundle connection point designations) | Order of groups in the scheme is the order of numbering. |
| Connection group | one of: general connections; connections on PLC connection points (excluding card supply and bus cable); connections on PLC I/O single-point or variable PLC connection points; a specific device (DT); a grouping value | "Grouping" is a free property available on connections, CDPs, potentials, signals and potential definition points. |
| Extent (scope) | individual connection, net, signal, potential/piping, up to each sensor/actuator (net) | All connections in one extent share the same designation, except where a subcounter differentiates them. |
| Connection format element | piping data, data of source-function page, data of target-function page, connection data, source-function data, target-function data, data of the object the group is based on, potential data, page, column, row, counter, subcounter, separator | Each is configured by its own sub-dialog. |
| CDP | position, symbol, "valid data" (all data / only connection designation / no connection designation), designation, "manually set" flag (reported by the connection), visibility | Automatically placed CDPs are "only connection designation". Unnamed ones show "????". |
| Online numbering format | named scheme; per device group: enabled flag + DT format; per connection-point group: enabled flag + designation format; nested-component flag; PLC-address flag; terminal sort-code flag; PE/N/SH protection flags | Separate from offline numbering formats. |
| DT format | ordered format elements: identifier, counter, page, column, row, separator; "keep prefix"; "keep letter elements of counter" | |
| Offline numbering format | scheme containing page, column, row, identifier, four counter types, separators; keep prefix, keep counter, keep letter elements | Separate from online formats. |
| PLC-data numbering scheme | name, ordered format groups (terminals, pins, devices), net extension list | Group order has no effect. |
| Identifier set | scheme mapping each function definition to one or more identifiers (semicolon-separated; first is the default) | Built-in sets for common standards; the legacy set is read-only. |
| Identifier subclass scheme | rows: subclass identifier, purpose/task text, product examples, comment (last three multilingual) | |
| Connection point designation / description set | per function definition and per connection point: up to 10 recommended designations and 10 recommended descriptions | Stored in project settings; exported with them, referenced by function definition. |

**Common format-element settings.** Most elements have: minimum number of digits (non-negative integer, 0 = variable width; longer values are never truncated) and filler character (used for left padding; not allowed when width is variable). Properties additionally have suppress-if-empty and suppress-if-zero, each optionally also suppressing the preceding and/or following separator, and an output language for multilingual values.

**Separator element.** Choices: blank (count of spaces), line break (count; connection numbering only), or "other characters" (free text; digits, letters and special characters, except the characters hash, less-than, greater-than, which must be escaped by a preceding backslash in connection numbering). With "other characters" the count field is read-only and shows the length.

**Alphanumeric counter.** Counter may use a user-supplied alphabet (letters/digits only). Counting is bijective-base like spreadsheet columns, ordered left to right: with alphabet "AKS" the sequence is A, K, S, AA, AK, AS, KA, KK, KS, SA, ..., AAA, AAK, AAS, AKA, and so on.

**Net.** A subset of a signal that normally ends at terminals, pins and function connection points. A net extension lists function types that do not terminate the net; it is independent of any "net-connecting" property of the function and applies to every format group with extent "Net".

**Uniqueness rule for generated names.** When uniqueness is requested, a candidate counter is skipped if the resulting full name already exists in the checked range. If a format has counter and subcounter, the counter advances when the subcounter is at its minimum, otherwise the subcounter advances.

## Requirements

### NUM-001 Connection numbering: capabilities and process `[core]`
**Shall:** Seized Schematic shall automatically generate and manually accept connection designations in two separate steps, placing CDPs first and then writing designations onto them.
**Details:**
- Numbering works on connection data that is regenerated automatically at the start of every connection-numbering command (place, designate, align/format, delete).
- Placement and numbering have separate settings, executed as separate commands; designations are written onto placed CDPs. Both the designations and the CDPs created by the process can be deleted again.
- Potential-oriented and connection-oriented designation schemes must both be expressible.
- Manually pre-assigned and automatically generated designations coexist in one project; single connections can be excluded from numbering; a designation may be repositioned freely on the connection afterwards.
- Designations are not limited to digits: letters and special characters are allowed.
- Designations are available in schematic display, in lists and in forms (for label printers, tags, assembly connection lists).
**Acceptance:** Place CDPs on a page, run designate, see "????" replaced by generated names, then run delete and see the names removed.

### NUM-002 Connection groups, extent and subcounter scope `[core]`
**Shall:** Seized Schematic shall group connections into format groups by what they are attached to and shall apply one designation format per extent.
**Details:**
- Default grouping is by attached device kind (general, PLC, terminal, specific device, grouping value). The user-defined Grouping property adds free groups.
- Connections can use property data of connected functions, signals and potentials, plus a counter and a subcounter.
- For extent "Net", all connections in the net get the same designation, unless a subcounter makes them differ. The subcounter value is unique across the whole format group and increments automatically when otherwise identical names would occur.
- The subcounter has its own range (individual connection or net), so numbering can give one sub-number per connection or per net inside a larger extent.
**Acceptance:** With extent "Potential" and counter plus subcounter (range individual connection), three connections on one potential get x.1, x.2, x.3.

### NUM-003 Sensor/actuator search for PLC-attached connections `[core]`
**Shall:** Seized Schematic shall support the extent "up to each sensor/actuator (net)" for connections attached to PLC connection points.
**Details:**
- The search starts at PLC connection points of category PLC connection point, groups single-point I/O and variable: digital input and analog input points look for a sensor; digital output and analog output points look for an actuator; for variable (multi-function) points the direction comes from the signal type set on each connection point, checked on every point of every function.
- A reached connection point is interpreted through its signal type: sensor, power supply, source, digital output, analog output and bus output (and bus source) are read as a sensor; actuator, device power supply, digital input, analog input and bus input are read as an actuator; undefined stays undefined. For example, a point whose signal type is digital input is treated as an actuator.
- If the reached connection point has none of these signal types, the search continues through the connection points listed in its "transfer potential to" setting; if none, the search ends. For connection symbols, the symbol's transfer logic is used.
**Acceptance:** A PLC DI point wired via a terminal to a sensor: the connections before and after the terminal share one designation; the search stops at the sensor.

### NUM-004 Connection definition point placement rules `[core]`
**Shall:** Seized Schematic shall place CDPs automatically according to configurable rules.
**Details:**
- Default location is the centre of a connection section; for "start and end" placement the CDP is placed near the source or target function.
- No CDP is placed on a section shared by several connections (those connections are still designated; a user may add a CDP manually there).
- Section traversal order follows the plot frame's reporting direction, not source/target.
- A CDP's "valid data" property says whether it may carry a designation and other properties. Automatic ones are "only connection designation".
- A new CDP shows "????" until the connection has a designation; otherwise it shows the existing name. The designation text uses the Display-tab formatting.
- Existing CDPs: if a section already has a CDP able to carry a designation, no new one is added and the existing one is used. If a CDP unable to carry a designation sits exactly at the centre spot, it is converted to carry data, keeps its other properties, and a message is logged.
- If a CDP is placed manually with the "manually set" flag, the flag applies to the whole connection; the designation of the connection is taken from the graphically first CDP.
**Acceptance:** Place on a page where one section already has a data-capable CDP: no extra CDP appears on that section.

### NUM-005 Connection numbering schemes and settings dialog `[core]`
**Shall:** Seized Schematic shall keep connection-numbering settings in named schemes, edited in a four-tab settings dialog.
**Details:**
- Reached from project settings (Connections > Connection numbering) and via a "..." button next to the Settings field of the place, designate, align/format and delete commands.
- A scheme selector with toolbar (new, copy, delete, import, export) sits at the top; the title shows the project.
- Tabs: Filter, Placement, Designation, Display. The scheme to be used is chosen per command run.
- Procedure to set up: choose/create scheme; in Filter tick trades and function definitions to number and untick excluded potential types (for example PE, SH); in Placement choose how often and where to place; in Designation define format groups; in Display define formatting; confirm.
**Acceptance:** Create a scheme, close and reopen settings, the scheme and its values persist.

### NUM-006 Filter tab `[core]`
**Shall:** Seized Schematic shall restrict connection numbering by trade, potential type and function definition.
**Details:**
- Applies equally to placing CDPs and to numbering; numbering both creates new CDPs and writes designations to CDPs placed manually.
- Trade: checkbox per trade. Potential type: checkbox per available potential type (untick to exclude, e.g. PE or SH). Function definition: checkbox per connection function definition.
- The "conductor/wire" function definition is split into four checkboxes: conductor (multi-line, inside a cable), cable (single-line, inside a cable), wire (multi-line, outside a cable), wire bundle (single-line, outside a cable).
- The delete command also honours this filter.
**Acceptance:** Untick PE: PE connections get no CDP and no designation.

### NUM-007 Placement tab `[core]`
**Shall:** Seized Schematic shall let the user choose the CDP symbol, the placement frequency and alignment.
**Details:**
- Symbol group: shows number/name and preview of the symbol placed on CDPs; a selector dialog lets the user choose another symbol or variant.
- Number of placements, exactly one of: on every individual section (centred, none on multi-connection sections); once per connection (graphically first section, order from plot frame reporting direction); once per page (graphically first section on each page, so a multi-page connection shows its name on every page); at start and end (graphically first and last section, near source/target).
- Notes: once-per-page and once-per-connection are satisfied by an existing data-capable CDP anywhere on the connection (per page respectively); a non-data CDP at the exact spot is converted.
- "Align placements with each other": when on, CDPs on sections that run parallel, have constant spacing and share a coordinate range (X for horizontal runs, Y for vertical runs) form a group and are aligned along the first graphical CDP of the group; if that one lies outside the common range, the next is tried; if none lies inside, the CDPs are moved into the range. Parallel sections with unequal spacing are not grouped. When off, no alignment is done.
**Acceptance:** Three parallel equally spaced verticals with option on: CDPs share the same Y; with unequal spacing they do not.

### NUM-008 Designation tab and numbering order `[core]`
**Shall:** Seized Schematic shall manage up to 20 ordered format groups per scheme.
**Details:**
- The list shows each group's connection group, extent and a format preview; toolbar for new, edit, delete, reorder; a "Net extension" button opens the net-extension dialog.
- Function definitions may be combined into one group using wildcards (*).
- Groups are processed top to bottom; a connection numbered by an earlier group is not touched by later ones. The general-connections group therefore belongs at the end; if it is first, it absorbs everything.
- Inside a group, the first matching connection (in the graphical order of the plot frame) is numbered first, then the rest of the group's extent in graphical order.
**Acceptance:** Groups PLC, terminals, general: PLC-attached wires use the PLC format; moving general to first makes all wires use the general format.

### NUM-009 Display tab `[core]`
**Shall:** Seized Schematic shall format connection designations on CDPs by distance and text format, or by a default property arrangement.
**Details:**
- Property tree with levels Distance (horizontal offset from vertical sections; vertical offset from horizontal sections; applies to the whole block if the designation is docked to another property) and Format.
- Alignment of text: 12 insertion-point positions (upper/middle/base/lower in left/centre/right). Additional legacy alignments (special left/right/centre and "JIC" variants) exist for imported legacy projects: text shifted down 2 mm and, by direction, 5 mm sideways; for special left/right the 5 mm is applied left/right irrespective of font size and angle.
- Further text properties (colour, size, etc.) are in the same table.
- "Use default": automatically placed CDPs get the same property arrangement as manually inserted ones, taken from the default arrangement saved for the CDP's symbol variant, or a built-in default connection arrangement if none; table is then disabled and ignored. Applied by place and by align/format.
**Acceptance:** Set horizontal distance 2 mm; after align/format, designations are offset 2 mm from vertical wires.

### NUM-010 Format groups: create, edit, delete `[core]`
**Shall:** Seized Schematic shall provide a formats dialog for defining a format group.
**Details:**
- New/edit opens "Connection numbering: Formats". Fields: connection group (predefined entries, or "Device..." / "Grouping..." which open a selection list of project DTs (full and visible DT shown) or of used grouping values, with the chosen value displayed); extent drop-down; available format elements (single selection; moving one opens its sub-dialog); selected elements as a table (name, preview symbol, value) with edit, delete, move up/down; read-only preview; checkboxes to overwrite terminal designations, interruption-point designations and bundle-connection-point designations with the connection designation (value taken from the first connection joined to it).
- Predefined connection groups: general; PLC-attached (card power supply and bus cable are handled separately, so can be numbered as general); PLC I/O single-point or variable (inactive points ignored; multi-function points only if signal type makes them input or output); device; grouping.
- Format element letters in preview: piping data, page data of source (Pb), of target (Pe), connection (W), source function (B), target function (E), group-base object (O), potential, page (S), column (P), row (R), counter (C), subcounter (Cs), separator.
- Page element prints the page name without page subcounter; column and row print the position of the source or target device.
- Delete removes a selected group. Edits are saved into the scheme.
**Acceptance:** Create group "terminals" extent Net with counter; preview shows the counter placeholder; delete removes it.

### NUM-011 Connection format sub-dialogs: properties, page/column/row, separator `[core]`
**Shall:** Seized Schematic shall provide configuration dialogs for property, page/column/row and separator elements.
**Details:**
- Properties dialog: category filter (all, data, settings, ...) listing properties not yet formatted; text search over names and values (no operators or wildcards; clear button restores); minimum digits; filler; suppress empty (with preceding/following separator suppression); suppress zero (same); language; "show data of individual connections" (on: each connection's own value; off: the first connection's value is used for the whole extent).
- Page/column/row dialog: origin "from source" or "from target"; minimum digits; filler; show data of individual connections (same semantics). To re-use existing designations on repeated runs, this must be off, since per-connection values may differ in an extent.
- Separator dialog: see common separator rules (blank, line break, other characters; count).
**Acceptance:** Property with min digits 3 and filler 0 and value 7 prints 007.

### NUM-012 Connection counter and subcounter element `[core]`
**Shall:** Seized Schematic shall provide a configurable counter/subcounter element for connection formats.
**Details:**
- Reserved numbers per page: spare block size; after the last count on a page, the next page starts at the next multiple of the block (block 100, last 230 gives 300; block 50, last 230 gives 250). 0 = none reserved.
- Min digits, filler as common.
- Direction: by row (left to right), by column (top to bottom), or per plot frame logic. All connections are first sorted graphically together across format groups; only the direction of the first counter/subcounter in the first format group that has one is evaluated.
- Number by devices: connections between two devices are numbered in schematic order instead of by direction; connections between devices with identical DT but no displayed DT (DT adoption) are included. Meaningful only with extent individual connection.
- Alphanumeric counter option with alphabet (see data model).
- Reset per structure/page: counter returns to its start value when the reset criteria change (criteria in the counter reset range dialog); otherwise numbering is continuous. Intended for cases where names would otherwise differ anyway; use a subcounter to separate otherwise equal names.
- Counter is a subcounter: marks the element as subcounter; subcounter-specific settings are disabled otherwise.
- Suppress first counter/subcounter: for subcounters, hides the first value of each extent (per potential, say); for counters without a reset range only the first counter in the project is hidden; with a reset range, the first is hidden at every reset. Example: potential extent, counter, separator, subcounter (individual connection) gives "1. / 1.2 / 1.3" rather than "1.1 / 1.2 / 1.3"; adding "including previous separator" gives "1 / 1.2 / 1.3".
- Range of the subcounter: net or individual connection.
**Acceptance:** Counter reserved 100: last number on page 1 is 230, first on page 2 is 300.

### NUM-013 Counter reset range `[core]`
**Shall:** Seized Schematic shall let the user define when a counter restarts.
**Details:**
- Opened from the counter dialog when reset is enabled. The counter restarts whenever any ticked criterion changes.
- Criteria: each structure-identifier block (functional assignment ... user-defined) and each sub-identifier of a block; page; subpage; schematic path (per column or per row depending on plot frame).
- Prefix signs and separators between structure identifiers come from the project's extended structure settings and are not editable here.
- Criteria are evaluated on the source functions or on the target functions of the connections (radio choice).
- The "avoid identical designations per reset range" option in the designate command uses this range (counters only, not subcounters).
**Acceptance:** Reset per page: first connection on every page gets the start value.

### NUM-014 Net extension (connection numbering and PLC-data numbering) `[core]`
**Shall:** Seized Schematic shall allow net boundaries to be widened by listing function types that do not end a net.
**Details:**
- One list per scheme (connection numbering scheme or PLC-data numbering scheme); opened by a Net extension button on the Designation tab / PLC settings dialog.
- Left: tree of all functions (a whole category can be moved at once); right: "net extended with" list; move with arrow, delete selected, popup "Select all" on the list.
- Applies to every format group with extent "Net" in that scheme and is independent of the function's own net-connecting property.
**Acceptance:** Add terminal to the list: two wires on either side of a terminal become one net and share a designation.

### NUM-015 Place connection definition points command `[core]`
**Shall:** Seized Schematic shall provide a command that places CDPs for selected connections, pages or the whole project.
**Details:**
- Selection: connections in the editor or connection navigator, or pages/project in the page navigator. Command in the Connections tab ("place definition points").
- Connections are regenerated first. The dialog has a Settings field (scheme chooser with "..." to the settings dialog).
- Placed CDPs get all properties reset to undefined (neutral) and show "????" if the connection has no designation.
**Acceptance:** Run on a project: every eligible section has a CDP and no designation text except "????".

### NUM-016 Designate connections command `[core]`
**Shall:** Seized Schematic shall write connection designations onto CDPs for the selection.
**Details:**
- Needs source and target of each connection in the selection; scope and sub-scope are both honoured; each connection adopts the designation of its scope according to settings.
- Dialog: scheme chooser; table of start value and increment for each format group that contains a counter and/or subcounter; "Group" checkbox per group to use one start value/increment for all its counters (otherwise each counter has its own); order follows format group order then counter order. Increment 0 is allowed: counter does not advance and the next free value is found per the uniqueness setting.
- Overwrite: all; all except "manually set" (flag read from the connection); none (keep existing, number only empty or those containing "?"). In except-manual and none modes existing designations are adopted: connections added to an existing scope take the scope's designation; if several exist, the graphically first is used and the others overwritten (so same-signal wires get the same name on renumber). CDPs of connections excluded by these modes take the designation of the underlying connection.
- Avoid identical designations: none (duplicates allowed); in the selection; in entire project; per counter reset range. With uniqueness on, existing names (including those assigned earlier in the same run by prior groups) are skipped by advancing counter or subcounter; if both exist, counter advances when subcounter is at its minimum, otherwise subcounter. Examples: existing 001.1 and counter at its minimum gives next 002.1; existing 002.2 gives 002.3. Multiple equal designations in one extent are allowed if the whole extent is selected and the format elements do not come from individual connections (e.g. page number plus subcounter at extent "Signal" gives 1-1 on all).
- Visibility: do not modify (default; hidden stays hidden); all visible; once per page and extent (first connection visible, rest hidden).
- "Mark as manually set": sets the flag on all CDPs designated in this run.
- "Preview of result" opens the preview dialog before applying.
**Acceptance:** Start 10, increment 10: first two connections get 10 and 20.

### NUM-017 Preview of connection numbering result `[core]`
**Shall:** Seized Schematic shall show and allow editing proposed connection designations before they are applied.
**Details:**
- Table columns: source (full DT and connection point designation), target (same), current designation, new designation (cells differing from current are highlighted). New designation is editable.
- Context menu: standard table items plus "keep old connection designation" for the selected rows.
**Acceptance:** Edit one new value, confirm; that value is applied.

### NUM-018 Align and format connection designations `[core]`
**Shall:** Seized Schematic shall restore original position and formatting of CDPs per current settings.
**Details:**
- Connections regenerated first. Dialog: scheme chooser; which CDPs: all; only those that may hold just a connection designation; those that may hold a designation (all data or only designation; "no designation" CDPs are skipped); checkbox to keep position and format of CDPs whose connection is flagged manually set.
- Valid-data values: all data, only connection designation, no connection designation.
**Acceptance:** Move a designation, run command: it returns to the placement/format of the scheme.

### NUM-019 Delete connection designations `[core]`
**Shall:** Seized Schematic shall delete connection designations and optionally empty CDPs.
**Details:**
- Reached from the drop-down of the designate command; connections regenerated first; scheme chooser (its filter applies; filter editable via "...").
- Modes: only designations (CDPs stay); only empty CDPs (those with valid data "only connection designation" and an empty or "????" designation); both (designations of all CDPs removed and designation-only CDPs deleted).
- Checkbox to keep manually set connections: their CDPs and names are not deleted.
**Acceptance:** Mode "both": designation-only CDPs vanish and others lose their text.

### NUM-020 Online device numbering: purpose and behavior with functions `[core]`
**Shall:** Seized Schematic shall number devices automatically at the moment they are inserted or created.
**Details:**
- The DT is computed on insertion and immediately available. New and copied devices, and devices inside macros, can be numbered; numbering can be switched off globally (empty-field mode) or per device group (format).
- Predefined or user-defined formats.
- Effect on functions: functions inserted are numbered; already placed ones keep their numbering; unplaced functions in the project are taken into account when finding free numbers; connected functions stay connected; free functions that existed only through parts have highest priority for their number.
**Acceptance:** Place three contactors: they get K1, K2, K3.

### NUM-021 Online numbering format rules `[core]`
**Shall:** Seized Schematic shall validate and compose online DT formats from identifier, page, column, row, counter and separator elements.
**Details:**
- A format must contain an identifier. No element may contain a period (except as separator): the period denotes a subordinate level.
- Preceding sign (dash): shown only if enabled for the device group (-M3 versus M3).
- Identifier: taken from the active identifier set via the function definition; standard dependent (e.g. motor M; PLC point differs by standard; containers by standard). Normally letters; may be multi-letter (MTR). In the DT the identifier precedes the counter; page and the like may surround it (-2MTR3: page before identifier).
- Page: page name of the placement page; must precede the counter; if between identifier and counter, a minimum digit count is mandatory (e.g. page 002 with 3 digits, filler 0 gives M0023 for counter 3).
- Column and row: position designation (path or schematic position depending on page orientation); same minimum-digits rule when between identifier and counter.
- Counter: normally digits, may contain letters; must be last in the format so the existing counter can be recognised.
- Separators: only allowed between identifier and counter; any characters including blanks. If the separator is a period, minus or a structure-identifier prefix sign, the component between identifier and counter is automatically wrapped in round brackets; the bracket display is switchable by a "hide brackets in DT" project setting.
**Acceptance:** Format page, identifier, separator ".", column, separator ".", counter yields -2F(.4.)3.

### NUM-022 Online numbering settings `[core]`
**Shall:** Seized Schematic shall provide a project-level settings page for online numbering.
**Details:**
- Identifiers: choose identifier-set scheme (with "..." to edit/create). Identifier subclasses: choose scheme (with "...").
- On symbol insertion (new devices, from insert centre or device navigator): modes empty field (no DT assigned, neither visible nor full), number (visible and full DT assigned), number with flag "?" (as number, plus a question mark placed before the identifier; flagged devices can later be renumbered independently of others). Numbering format selector with "..." to manage formats (create, edit, copy, delete, import, export).
- On insertion of macros and copies: do not modify (inserted unchanged, structure identifiers come from the page), number, number with flag "?", with prompt (open insertion-mode dialog every time). Numbering format selector. "Number prefix if existing" (available with Number): renumbers the prefix of DTs of copied devices, only for device groups with "keep prefix" set. Example with prefix numbering on: copying M1 five times gives 1M1, 2M1, 3M1, 4M1 (versus 1M1, 1M2, 1M3, 1M4 with it off); copying 3M1 gives 4M1, 5M1, 6M1, 7M1 (versus 3M2 ... 3M5).
- Button opening the connection point designations/descriptions editor.
**Acceptance:** With "Number with flag ?": a new coil shows -?K1.

### NUM-023 Online numbering formats dialog `[core]`
**Shall:** Seized Schematic shall manage named online numbering formats with a DT tab and a Designations tab.
**Details:**
- Scheme selector with toolbar (new with name and description, copy, delete, import, export). Also reachable from the standards-exchange wizard's numbering step.
- DT tab: per device group (general devices, mechanical devices, cables, PLCs, plugs, device boxes, terminal strips, fluid devices, fluid connection splicers/line connectors): checkbox "number on insertion" and a field showing the DT format with a "..." button to edit it. Unticked groups are not numbered (they get identifier and counter, but the counter is not advanced). "Number nested components" checkbox controls numbering of components belonging to a superior component.
- Designations tab: per connection-point group (terminals, pins, device connection points, PLC connection points, busbar connection points) a checkbox and format field. PLC addresses checkbox. Terminal sort codes checkbox: when on, inserted terminals with sort codes get the strip's highest sort code incremented so they land at the end, preserving relative order and keeping consecutive terminals together; if any inserted terminal has a sort code, all others (except graphically sorted ones) get one; when off, sort codes stay unchanged and terminals sort among existing ones (possibly splitting multi-level terminals). Checkboxes "do not modify PE, N and SH terminals" and "... pins" leave those designations untouched.
**Acceptance:** Untick the terminal-strip group: new strips are not advanced in counter.

### NUM-024 DT format dialog and element sub-dialogs `[core]`
**Shall:** Seized Schematic shall provide an editor for DT formats and for each element.
**Details:**
- Two lists (available / selected) with move right, edit, delete, up, down; read-only preview. Elements: identifier (I), counter (C), page (S), column (P), row (R), separator.
- Checkbox keep prefix: when on, a prefix in the DT is retained (e.g. circuit number of fluid devices); off removes it. Checkbox keep letter elements of counter: numeric part increments, letters stay.
- Element dialog: minimum digits, filler, and for counters start value (0 or higher), alphanumeric counter checkbox and alphabet.
- Separator dialog (also used in PLC address format editing): blank with count, or other characters; count disabled for other characters.
**Acceptance:** Counter start 10, digits 3, filler 0 produces 010 for the first device.

### NUM-025 Preceding sign display setting `[core]`
**Shall:** Seized Schematic shall let the user choose per device group whether the displayed DT carries a preceding sign.
**Details:** Project setting "set preceding sign" with a checkbox per device group (general devices, terminal strips, plugs, device boxes, and others). Checked: -M1; unchecked: M1.
**Acceptance:** Toggle general devices: displayed DTs change between -M1 and M1.

### NUM-026 Automatic numbering of new devices and devices without DT `[core]`
**Shall:** Seized Schematic shall number new devices on placement or creation, or leave them without DT.
**Details:**
- Settings: "On symbol insertion" = number plus chosen format; only the device groups ticked in the format are numbered; counter increments when the format has one.
- Placing a symbol: the component properties dialog opens with the proposed displayed DT filled in.
- Creating without placement (device navigator, tree, new): choose function definition; if the project root was selected, the proposal has no structure identifier; if a structure identifier node was selected, the proposal includes it.
- Empty-field mode: displayed and full DT stay empty for both flows; device appears in the tree without DT.
**Acceptance:** In empty mode a placed symbol has an empty DT field.

### NUM-027 Macros, copy, cut and paste numbering `[core]`
**Shall:** Seized Schematic shall apply the configured numbering mode when macros or clipboard content with devices are inserted.
**Details:**
- Modes as in settings (do not modify, number, number with flag, with prompt). Only device groups ticked in the chosen format are renumbered; the counter increases per device.
- Do not modify: original DTs retained; no counter change.
- Paste repeatedly: after the first click, further clicks reuse the chosen mode; Esc cancels the action, after which a new paste can pick a different mode.
- With prompt the insertion-mode dialog appears at each paste of a macro or clipboard content (also for duplicate command).
**Acceptance:** Copy K1, paste with number: the copy is K2 (first free).

### NUM-028 Insertion mode dialog `[core]`
**Shall:** Seized Schematic shall offer a dialog that chooses numbering behavior at insertion.
**Details:**
- Options: do not modify (displayed DT unchanged, counter not incremented, full DT receives the page's structure identifier if the original lacked one; duplicates of main functions with equal DT, or functions with equal DT and connection point designation, are reported in the message log); number (counter starts at the first free value of the identifier, e.g. F1,F2,F3 become F23,F24,F25 when F1..F22 exist); number with flag "?" (same, shown -?F23 ...).
- Numbering format selector (adopts back into the global setting; "..." to create); which device types are numbered depends on the format.
- "Number prefix if existing" with keep-prefix on: examples M1 -> 1M1, 2M1, ...; unselected -> M1, M2, ...; 3M1 -> 4M1, 5M1 ...; unselected 3M2, 3M3...
- "Number circuit number if existing" replaces the previous field for fluid functions when the project uses the trade identifier (media code) as identifier; it numbers the circuit number (which is the counter).
- "Always use this insertion mode": remembers the choice and hides the dialog; re-enabled by selecting "with prompt" in settings.
**Acceptance:** Tick "always use": next paste shows no dialog.

### NUM-029 Excluding device groups from online numbering `[core]`
**Shall:** Seized Schematic shall allow turning off online numbering per device group.
**Details:** In the DT tab of the user-defined online numbering format, unticking a group means devices of that group receive identifier and counter but the counter is not incremented. Save the scheme.
**Acceptance:** Untick plugs: three new plugs all show the same counter.

### NUM-030 Connection point designation and description sets `[core]`
**Shall:** Seized Schematic shall store ten recommended designations and ten recommended descriptions per connection point of each function definition.
**Details:**
- Stored in project settings; exported/imported with them, by reference to function definitions (re-matched on import). Best maintained in the basic project.
- When a function is created, connection point designations default to "1" (and so on by point); in the connection point logic dialog the user picks from the recommended list or types a value. Values are stored on the function, not referenced.
- Example: NO contact defaults 1,2; sets such as 13/14, 23/24, 33/34 offered; choosing 23/24 stores them on the function.
- A connection point description is an additional non-identifying text.
- Function definitions with variable connection point count use "n" for the count; a point numbered "z" is the last point. The function takes its count from the symbol; the last point uses "z" data and the others use "n" data. Unplaced variable functions need the count entered by hand. Logic data (potential transfer, target tracking) of variable functions must be set manually. Every category has variable functions.
- Single-line representation has special function definitions (including variable ones), except terminals and plugs, which use the normal ones.
- Logic information of the function definitions is fixed and not user-editable (symbol macros can be made for special logic).
- Editor dialog: search over trade, category, group, function definition; table with columns trade, category, group, function definition, connection point (number, n or z), potential type, columns 1..10 (only these editable); two tabs, designations and descriptions.
**Acceptance:** Enter 13 and 23 in slots 1 and 2 for a contact point; a new contact offers both.

### NUM-031 Identifier sets and identifier dialog `[core]`
**Shall:** Seized Schematic shall support identifier sets assigning device identifiers per function definition.
**Details:**
- Sets are project-specific schemes for different standards, countries, customers; identifiers can be several characters (KT, KTP). Built-in sets for common standards; the legacy set cannot be modified. Schemes can be exported/imported. Best kept in the basic project.
- The set chosen in online-numbering settings determines the identifier copied into the DT when a function is created; it can be changed by hand; identifiers are stored on the function, not referenced.
- Editor: scheme selector with toolbar, search (trade, category, group, function definition), table with those four columns (read-only) plus Identifier (editable); several identifiers per cell separated by semicolons, the first being the default on insertion.
- Creating: new scheme with name, then fill identifiers; selecting: choose set in Identifiers field, choose subclass scheme or define one.
**Acceptance:** Set Motor to "MTR": a new motor shows MTR1.

### NUM-032 Identifier subclasses `[ext]`
**Shall:** Seized Schematic shall allow identifier subclasses with explanatory texts.
**Details:** Project scheme-based table: new row at end, delete row, search over all columns, columns subclass, purpose or task, product examples, comment (last three multilingual and translatable), sortable ascending/descending by double-click on a header. The component properties dialog's displayed-DT field offers the subclasses of the identifier through its context menu and inserts the chosen characters.
**Acceptance:** Define subclass "KA" under K; it appears in the DT field's menu.

### NUM-033 Offline numbering: purpose and range `[core]`
**Shall:** Seized Schematic shall renumber many devices in a batch, limited by the selection.
**Details:**
- Placed and unplaced devices; whole project or selected ones; manual adjustment afterwards; messages for logical problems; predefined or own formats.
- Launch: from page navigator, graphical editor, or device navigators (Devices tab, Number).
- Range by selection: project in page navigator, or the "apply to entire project" option: all selected placed and unplaced functions of the project. Pages: all placed main functions on those pages, plus matching placed auxiliary functions on unselected pages and matching unplaced auxiliary functions. Components selected in the editor: the selected ones with matching auxiliary functions (same pattern for the page case). Devices or structure identifiers selected in a navigator: those placed and unplaced functions plus matching auxiliary functions.
**Acceptance:** Select one page: devices on others stay unchanged except auxiliaries belonging to numbered mains.

### NUM-034 Offline numbering: affected functions, unplaced and nested devices `[core]`
**Shall:** Seized Schematic shall define which functions offline numbering touches and how placement and nesting are handled.
**Details:**
- Influenced: overview placements, single-line functions, part placements, terminal strips, plugs, cables. Not influenced: graphical and external functions, potentials, interruption points, plain connections, cable connections and auto-generated cables.
- Graphic-type functions are never numbered (no logic); external-type are never numbered but counted as targets. If the main function is graphic or external, the whole device is skipped.
- Unplaced main functions with page/column/row in the format (terminal strip definition, plug definition): placement comes from the graphically first placed terminal or pin.
- Nested devices: normally only the superior device is numbered, and nested ones follow through the DT. Example with identifiers K,U,X,A start 10 increment 10: K1 becomes K10; box U1 becomes U10; a coil K9 nested by box U1 is not listed in the preview (suppressed) and in the result becomes U10-K9; a terminal strip nested by DT follows its superior (shown U10 in preview, X2 under U10 in result); a coil nested by another box U2 results in U20-K9.
**Acceptance:** Nested coil under box renamed from U1 to U10 gets U10-K9 without being separately numbered.

### NUM-035 Offline numbering command and dialog `[core]`
**Shall:** Seized Schematic shall provide a numbering dialog assigning formats and parameters per identifier.
**Details:**
- Dialog lists all devices of the range (main functions plus their auxiliary functions, including unplaced or off-selection ones). Filter drop-down (only main functions): choices of saved filters, "not activated", dialog for create/edit/delete/copy/export/import; context actions deactivate / reactivate last filter for quick toggling.
- Table of identifiers with columns: identifier; format (one numbering format per identifier, default exists); number (checkbox; off skips); only number marked ones (renumbers just devices flagged "?"); start value (0 or higher); increment (1 or higher, reserves ranges); group (on: all DTs starting with the identifier, e.g. K, KT, KA, are numbered; off: only DTs whose identifier is exactly it). Example: coils K1, K1, KT1, KA1 with start 1 increment 1: group on gives K1, K2, KT3, KA4; group off gives K1, K2, KT1, KA1.
- Checkboxes: also number devices controlled by PLC (DT influenced by PLC address); also number cables whose DT is made of source/target.
- Settings button leads to the numbering formats dialog. Preview-of-result checkbox. Standard table context menu.
- Procedure: choose scope, optionally filter, select format per identifier, tick preview, confirm; apply.
**Acceptance:** See group example above.

### NUM-036 Offline numbering formats `[core]`
**Shall:** Seized Schematic shall manage offline numbering formats separately from online ones.
**Details:**
- Scheme toolbar (new with name and description, delete). Elements: page (S), column (P), identifier (I), line (R), counters consecutive by rows (CL) or by columns (CC) across all pages, page counters consecutive by rows (SL) or columns (Sc) restarting at the start value on each page, separator. Keep prefix; keep counter (entire counter with letters and digits but no subcounters); keep letter elements of counter (counter T3 keeps T). Selected-element list with up/down.
- Element dialog: minimum digits and filler (4 and "0" gives 0001); counter-only: "counter is a subcounter" (restarts at start value whenever the other parts change; otherwise independent), alphanumeric counter plus alphabet. Separator: blank with count or other characters.
- Page-based formats cannot correctly number 3D layout-only parts (e.g. wire duct, mounting panel) that have no schematic counterpart: use a format without page element (e.g. default).
**Acceptance:** Format identifier plus page-counter-by-rows restarts at 1 on each page.

### NUM-037 Offline numbering preview `[core]`
**Shall:** Seized Schematic shall show an editable preview of offline numbering.
**Details:**
- Row per numbered main and auxiliary function that has a displayed DT (functions adopting a DT elsewhere are not listed). Fixed columns: error (red cell; selecting it prints the error text in the message area), identifying name, all connection point designations, new DT (editable; changed values highlighted in yellow), automatic function text, placement (page). More columns via configure-view. Changing a DT may update cross-references.
- Context action "use original DT" restores the old DT in that row, highlighted. Copy/paste of DT cells supported. Confirming transfers to the schematic.
**Acceptance:** Edit a new DT, then "use original": the row shows the old value.

### NUM-038 PLC-data numbering: concept and principle `[ext]`
**Shall:** Seized Schematic shall number devices, terminals and pins from the PLC connection point they are connected to.
**Details:**
- Use case: standards (NFPA-like, GOST-like) where the DT or terminal designation reveals the PLC point.
- Only devices whose main function is in range are numbered; their auxiliary functions are always included. Output: DT changes for main functions at an output when the point is an actuator, or at an input when it is a sensor. Terminals and pins change their own designation, with separate formats (e.g. for input E10.4 the terminal could read E10.4, X1:E10.4, X1:10.4 or X1:104 depending on settings). PLC connection points, PLC boxes, nested, graphical and external components are not numbered. Only digital and analog inputs/outputs are considered; general PLC points are ignored.
- Marked functions can be excluded from ordinary DT or terminal numbering.
- PLC address components for formats are evaluated from the address format of the PLC settings: first = last counter (bit), second = next-to-last counter (byte), third = card/slot/module, fourth = device/network participant, fifth = network bundle; plus the identifier for the data type (I, O, %IX, %QX). Also entire address, byte, bit, separator, identifier.
**Acceptance:** Input E10.4 yields a terminal designated per chosen format.

### NUM-039 PLC-data numbering: properties on functions `[ext]`
**Shall:** Seized Schematic shall track and control PLC numbering per function.
**Details:**
- "Numbered using PLC data": set automatically by the numbering run (if the mark option is on) and also manually settable. Later DT/terminal/pin numbering can include or skip these. Example: three of five terminals numbered from PLC; plain terminal numbering of all five would discard those designations unless flagged ones are excluded.
- "Continue numbering with PLC data beyond this function": per function, in the properties dialog of the function's category tab; extends the range past a function where it would stop; follows the same group and extent after it.
- "Prevent numbering with PLC data": on a PLC connection point, excludes everything connected to it.
**Acceptance:** Set prevent on point A1: devices on A1 keep their DT after a PLC numbering run.

### NUM-040 PLC-data numbering: settings, format groups and extents `[ext]`
**Shall:** Seized Schematic shall store PLC-numbering schemes of format groups.
**Details:**
- Settings dialog: scheme selector, format group list with new/edit/delete, net extension button. Group order irrelevant.
- Format dialog: group (terminals, pins, devices; a group already defined is not offered again); devices group changes only DT of general functions, not boxes, device connection points, PLC points, busbars, cables, plugs, terminal strips.
- Extent: directly connected first target (only the first target e.g. the first terminal); net (all ends of common connections plus net extensions); up to first sensor/actuator (all devices on the direct path up to the first one, from which the symbolic address is taken); up to each sensor/actuator (net) (search for sensor from inputs and actuator from outputs through the whole net; others are numbered by DT numbering if main functions; terminals and pins also numbered).
- Elements for terminals/pins: data of PLC connection point (T; includes full address), data of PLC address (A; components), separator. For devices: identifier (once), PLC point data, PLC address data, page (once), column (once), line (once), separator. Bit = first component, byte = second.
- Preview field (read-only) and list editing as in other format editors.
**Acceptance:** Extent "directly connected first target": only the first terminal is renamed.

### NUM-041 PLC-data numbering: element sub-dialogs `[ext]`
**Shall:** Seized Schematic shall provide property, page/column/row, identifier and separator dialogs for PLC formats.
**Details:**
- PLC data: category filter, min digits, filler, suppress empty, suppress zero (each with preceding/following separator suppression), language.
- Page/column/row: origin "from PLC connection point" or "from target"; min digits; filler.
- Identifier: min digits, filler.
- Separator: blank with count, or other characters (no line break here).
**Acceptance:** Page from PLC point with min digits 2 filler 0 gives 03.

### NUM-042 Run PLC-data numbering `[ext]`
**Shall:** Seized Schematic shall run PLC-data numbering and preview it.
**Details:**
- Selection: PLC connection points in editor or navigator, or pages with PLC points. Command: Devices tab, Number drop-down, "using PLC data".
- Dialog: scheme chooser ("..." edits); format groups used (read-only); overwrite: all, only those flagged numbered using PLC data, only those marked "?"; checkbox to mark affected functions; preview checkbox.
- Preview dialog: two tabs (terminal and pin designations; devices) with columns error, identifying name, current terminal/pin designation or connection point designations, new designation/DT (editable), function text, placement; context action to restore the original. Only functions with displayed DT appear; changing a DT may change cross-references.
**Acceptance:** Overwrite "only flagged": unflagged devices are untouched.
