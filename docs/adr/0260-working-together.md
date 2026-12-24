# ADR-0260: Working together: sections, subprojects, held data and project management on a server

**Status:** accepted (2026-12-23) · **Spec:** PRJ-016, PRJ-026, PRJ-054, PRJ-056, PRJ-076…081, EDT-041 (T14.16) ·
**Builds on:** ADR-0095 (multi-user), ADR-0098 (working sections and subprojects), ADR-0105 (SQL Server parts database),
ADR-0117 (rights)

## Context

ADR-0098 defined a section by the pages its filter lets through, limited only the navigators and the user's edits to it, and
left the administrator's dialog open to everyone because rights management did not exist yet. ADR-0095 refused edits of data
another user holds, but the dialog looked editable until OK. Project management kept its lists in a file, which several
workstations could only share through a network folder.

## Decision

**What a section is.** Its filter also takes in layout spaces and pre-planning segments. An object belongs to the section of
the page, layout space or segment it lies on. Overlap and filing off count all three. Pages of the general trade pass every
trade filter; a filter on fluid power passes hydraulics, pneumatics, cooling and lubrication too.

**Whole-project commands act on the section.** Numbering, connection updates, reports and compression compute their changes on
the whole project, then keep those of the section (`working_section::within`). Computing on the section alone would give
numbers that clash with the rest. A connection belongs to a section when one of its ends does. A report block is updated when
its first page lies in the section, else not at all. "Work temporarily in entire project" lifts all of it.

**Editors** are chosen from rights management, limited to a permission group if wanted. A name typed by hand that is not there
is kept and shown as such. Defining sections for others is a command of its
own, guarded by its right (ADR-0117).

**Filing off and storing back.**

* References to counterparts outside the section are kept as text on functions, interruption points, PLC connection points
  and contact images, with `@` where the subproject's own references go in the list.
* Storing asks first when the original was changed after filing off, or when the subproject holds something outside its
  section. The messages also go to message management, from where the user can jump to each object. An object of another
  section on a page deleted in the subproject is named too.
* Renaming, moving or deleting an original with subprojects, or a subproject, warns and can be stopped.

**Held data is shown read-only.** A properties dialog on data another user holds opens with its fields greyed and the holder
named. Refreshing makes it editable once the data is free. All objects of an edit are locked together or none (EDT-041). A
layout space is held as a whole. In structure identifier management, the first user has everything; the others edit
descriptions and supplementary fields, one user per identifier.

**The project management database** is a file or an SQL Server database. Both are behind one interface with three operations:
read the directories, read the projects, apply a list of edits in one transaction. The server's connection, login kinds and
encryption are those of ADR-0105, with a schema of its own in a catalogue of its own. The last fifteen server databases are
remembered without passwords. The projects themselves stay files: the paths in a shared database must be reachable under the
same name from every workstation.

**Changing a structure from project management** opens the project for the change and uses the same checks as the Information
view, so there is one set of rules.

## Consequences

* The list of managed projects from a server is cached for a minute in the dialogs that only show it; the management dialog
  reads it each time it opens.
* The server side was written against the SQL Server client the parts database uses and is covered by a test that runs only
  with a server (`SEIZED_TEST_SQL_SERVER`). It passes against SQL Server 2022
  (ADR-0313).
* There is no revision of the whole project held by one user, so the conflict dialog names no such user: completing pages
  locks the pages it completes, like any edit.
