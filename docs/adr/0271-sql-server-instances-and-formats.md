# ADR-0271: SQL Server instances, and parts databases of other formats

**Status:** accepted (2026-12-23) · **Spec:** PART-003, UI-053, NEWS-001, NEWS-002, NEWS-025 (T14.20) · **Builds on:**
ADR-0064 (parts databases), ADR-0105 (SQL Server databases)

## Context

ADR-0105 reached a server by host and port only, so a named instance needed its port looked up by hand. Nothing listed
the databases of a server, an unsupported server failed later with a statement error, and a parts database of an older
format could be upgraded in a file but not on a server. The integrity check looked at part numbers alone.

## Decision

* **A named instance is written `host\instance`.** Its port comes from the SQL Server Browser of the host
  (`tiberius` feature `sql-browser-tokio`). With a port as well, the port wins and the browser is not asked.
* **The program's own driver is the only one** (UI-053). It speaks the server's protocol itself, so there is no ODBC
  driver to install or choose; the dialog names it. A choice of drivers would add a dependency on every workstation and
  change nothing in what is stored.
* **Test and list.** The dialog tests the connection, shows the server's version and lists the databases the login may
  open. SQL Server 2017 (version 14) is the oldest supported; Azure SQL reports version 12 and is taken by its edition.
* **Part selection may have a database of its own** (PART-003): a file or a server, with settings below
  `user.parts.selection` and a password of the session that parts management does not share. Delivered, both use one
  database. The database in use (`AppState::parts`) is part selection's, and with it that of everything the project does
  with parts, so a placed part and its later synchronization agree. The parts editor, the dialogs it opens and the
  actions of parts management exchange it for theirs while they run (`parts_use.rs`). Cloud databases and library
  collections stay sources of parts management.
* **Three states of a parts database's format:** current, older, newer. An older one opens read-only and is offered an
  upgrade. A newer one opens read-only and says so. This is also the answer to which program can open an upgraded database:
  every earlier one, for reading.
* **Upgrading a server's database** writes a back-up of the old rows to a file first, and changes the version only if nobody
  else did meanwhile.
* **The integrity check covers every record:** parts, addresses, accessory lists, placements and patterns without a name or
  number, and duplicates of each kind.
* **Selection lists are code, the company's additions are settings.** The lists of NEWS-025 are choices in
  `part_lists.rs`. Termination processing types can be added in a lookup table with a number, a key and a text per
  language; a routed connection's end gets that text.
* **Two connection categories were missing** from the built-in list. Categories a company adds therefore start at number 29
  instead of 27.

## Consequences

* Integrated login exists on Windows only, and a server login's password is asked for once per session (ADR-0105).
* A part that already used an added category by the number 27 or 28 now shows a built-in one and has to be set again.
* The parts database, its upgrade and the connection test pass against SQL Server 2022 (ADR-0313). Named instances and
  the operating system's login do not run there: its Linux container has neither.
