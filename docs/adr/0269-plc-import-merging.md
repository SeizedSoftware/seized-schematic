# ADR-0269: What a PLC import changes, and what it leaves

**Status:** accepted (2026-12-23) · **Spec:** PLC-017, PLC-023, PLC-024, PLC-025, PLC-040, PLC-042, PLC-043, PLC-044,
PLC-047 (T14.19) · **Amends:** ADR-0144 (its section *Import*)

## Context

ADR-0144 merged only the symbolic address across representation types. A point drawn on a multi-line and a single-line page
could end up with two plug designations after an import, and function texts were not merged at all. Parts were chosen by order number alone, although the variants of a device can share it.

## Decision

* **Matching.** Devices match by GUID, then by device tag; points by GUID, then by plug and designation, then by channel
  number within the subdevice. A device or point of the project answers to one of the file only. With `IMPORTMATCH` 1 the
  GUIDs are left out; 2 matches nothing and marks nothing for deletion.
* **A value goes where the user sees it.** Symbolic address, plug and channel designation follow one rule over the
  representations of a point: a representation whose shown value is already the file's is left alone, others take it, and
  an automatic value that already gives it is not written over with a manual one. A function text the point takes from its
  path changes at the path.
* **An empty value in the file never overwrites one of the project.**
* **Device tags.** The file's tag wins over the project's. A new device without one gets the next free identifier with a
  question mark: `?A1` after the identifier set of online numbering with *Assign identifier during import*, else `?1`.
* **Part variants.** Among the parts an identification fits, the first one with as many bus ports as the device counts,
  else the first. The variant is not guessed from a version text: the file has no attribute the recommendation defines for
  a part's variant.
* **Multi-function points** take the type of signal from the file. A point of one fixed kind keeps it, with a message.
* **Configuration values** go to the part reference property of the category *PLC data* with that name. One without such
  a property is left out with a message, not stored where nobody finds it.
* **Bus data** of a port that differs between representations is a warning (4023). The export takes the single-line one,
  and *Compress project* can remove the others.

## Consequences

* Importing the same file twice changes nothing the second time.
* There is no dialog comparing file and project before an import by names. The import is one undo step, and its messages
  name what was kept.
