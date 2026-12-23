# ADR-0217: Computed properties of the catalogue

**Status:** accepted (2026-12-23) · **Spec:** PRPA-001…039, PRPB-001…042, PRPC-001…055 (T14.2) · **Builds on:**
ADR-0002 (the property registry), ADR-0128 and the derived values of `derived.rs`

## Context

The property catalogue is generated from the spec's tables, so all 3,168 properties could be chosen in property lists,
forms, filters and texts from the start. About 560 of them are read-only, and most of those had nothing that gave them
a value: they were offered and always empty. The tables also stated types the program could not keep ("10 A" as a
number), and the text beside most properties was made from its key.

## Decision

* **One table of rules** (`seized_core::computed`) works out read-only properties from the document when they are read,
  by object class and key. `derived::value` and `derived::slots` ask it for what they do not derive themselves, so a
  computed property reads the same in dialogs, placed texts, filters, block formats, reports and scripts. Nothing is
  stored, so nothing goes stale.
* **No value rather than an empty or wrong one.** A rule that does not apply (the pin count of a motor) answers
  nothing. Counts answer 0 only where the thing counted could be there.
* **Classes that are no objects are carried.** The spec lists properties of "a terminal strip in reports" or "a 3D
  function". Their definitions are copied onto the class whose objects stand for them (`computed::carried`), so they can
  be chosen where those objects are shown.
* **The spec's table states what the program keeps.** Where the two differed, the table was corrected and the catalogue
  regenerated: texts with a unit are text, dates the program sets are read-only, diameters are lengths and not areas.
  Hand-written definitions may add an editor or a name but not another type, slot count or write permission.
* **What has no value is listed.** `property_model.rs` holds the read-only properties the program stores itself
  (`STORED`) and those nothing knows yet (`OPEN`). A key without a rule must be on one of them, and a key with a rule
  on neither, so the open list can only shrink.
* **Each requirement has a test named after it**, reading its rows from the catalogue: type, slots, write permission,
  description, storing, reading back and typing what is shown.
* **A number and a unit that begins with a digit always have a blank between them.** Without it 2 1/min was shown, and
  read back, as 21/min.

## Consequences

* A new row in the spec fails its requirement's test until it is computed, stored or openly listed.
* Rules that need the whole document (a device's functions, the page order) share a cache in `derived::Context`, which
  lives for one read of the document; a property list asks for them once per property.
* `date` and `time_of_the_day` of the project are the moment of reading, so a page that shows them differs with every
  output.
* Property names and descriptions are English in every program language, as before.
