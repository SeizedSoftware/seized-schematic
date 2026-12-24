# ADR-0277: Segment definitions, the pre-planning tree and planned macro values

**Status:** accepted (2026-12-23) · **Spec:** PRE-002, PRE-005, PRE-006, PRE-011, PRE-012, PRE-015, PRE-018, PRE-019,
PRE-040, EDT-051, EDT-054, MAC-022 (T14.22) · Extends ADR-0113

## Context

ADR-0113 stored segment definitions with rules that users had to type as JSON, and its tree could only add and delete.
Definitions travelled between projects with their object IDs, which joined unrelated ones.

## Decision

* **A definition's configuration** is one JSON text at the definition object: property rows, numbering, identifier
  rules, tabs, trade, icon, the order of a designation's components. It is an internal property; the dialog writes it
  and no user ever sees it. The rules are read and written together, and nothing reports on one of them alone.
* **The dialog edits drafts.** All definitions are copied on opening and written back as one undo step on *OK*, so
  *Cancel* also undoes deleting and importing.
* **Built-in definitions** can be changed, not deleted. A project stores one only once it is changed or used.
* **Numbering belongs to the definition**, not to the project: a pump and a line count apart.
* **Exchange is XML**, matched by identifying name. An import in the dialog offers the definitions for use. Those copied
  along with segments are marked *Do not use anymore*, so the project's own list does not grow by itself.
* **Links outside of what is copied** are dropped on paste, because they would point into another project, and kept on
  *Duplicate*, which stays inside one.
* **Planning levels** (EDT-051) are computed from the tree when a structure identifier is resolved, never stored.
* **Planned macro values** keep the value set they were taken from. When the macro's set has changed since, the
  segment shows it and can take the values again. A value may instead be a format of the segment's properties,
  evaluated once when the macro is placed: placed objects do not follow the segment by themselves.

## Consequences

* A definition's rules cannot be searched or reported one by one.
* Placeholder objects of one name in a macro count as one and get the same values.
