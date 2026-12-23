# ADR-0275: Choosing fluid device tags, trades and nesting

**Status:** accepted (2026-12-23) · **Spec:** FLU-014…016, FLU-018, FLU-020…022, FLU-024, FLU-025, FLU-036, PART-037,
PRJ-033 (T14.21) · **Builds on:** ADR-0108 (ISO 1219-2 tags), ADR-0234 (sample projects)

## Context

ISO 1219-2 tags were computed, but the dialogs showed them as plain device identifiers: no media code, circuit and item to
choose from, no rules of their own in the syntax check, no numbering of items by circuit. A trade could be filtered only
where it was stored. No delivered project used any of it.

## Decision

* **Select DT** shows a tree of the media code's circuits and items, with the next free number at each circuit. It
  replaces the two buttons for the next free numbers.
* **The syntax check has settings for fluid devices** of their own. With the media code as identifier they are always
  applied, and a prefix is refused, whatever the settings say: a digit before the media code would be read as part of it.
* **Offline numbering** has a table for fluid devices: start value and increment number the items of each circuit.
* **Tabular editing** can split the tag into media code, circuit and item. The three columns write one device identifier.
* **A trade is effective, not only stored.** Filters, sorting and reports read the function's own trade, else its
  definition's. A solenoid of a fluid library belongs to electrical engineering.
* **Trade and Subtrade are in the property table** of the function dialog. The subtrade is free text (FLU-016), beside it
  the subtrades in use for the trade and those its parts name. There is no catalogue to check it against; the check
  reports a device whose functions differ.
* **Nesting:** a fluid device box gives its tag to the fluid devices in it, by a setting; another lets the trades nest in
  each other; a third keeps fluid devices out of tag adoption.
* **Select trade** is asked when a part is placed from the insert center or the navigators, as when it is assigned.

## Alternatives considered

* *Three properties for media code, circuit and item:* they would repeat the device identifier and could contradict it.

## Consequences

* The sample "Hydraulics" switches the media code on and is numbered this way.
* The function definition library stays closed (ADR-0018): its report roles and designation sets come from the library.
