# ADR-0105: SQL Server databases for parts and dictionaries

**Status:** accepted (2026-11-18) · **Spec:** PART-001 *(rest)*, PART-002 *(rest)*, PART-003 *(partial)*, TRN-001
*(rest)*, API-035 *(rest)*, AUTO-053 *(rest)* (T6.39) · **Builds on:** ADR-0003 (the project database format),
ADR-0064 (parts databases), ADR-0091 (dictionaries)

## Context

A parts database or a dictionary can live on a Microsoft SQL Server instead of in a file, so a team shares one.

* The settings name the server, the database (catalog), the login and the user: either the operating system's
  login or a server login with a password. A single connection string can stand in for the separate parts
  (PART-001, PART-003, AUTO-053).
* A connection test tells whether the settings reach the database. A wrong password fails the test.
* A button creates an empty database (PART-002, TRN-001).
* `SetPartsDataSource` switches the parts source by action.

What exists:

* Parts databases and projects share one storage format: objects and their property rows in SQLite (ADR-0003).
* A `Session` persists every committed unit through a `ChangeSink`.
* A `PartsDb` is a session over such a file.
* Dictionaries are SQLite files with tables of their own (ADR-0091).

## Decision

* **Client: `tiberius`**, the pure-Rust TDS client.
  * TLS goes through rustls, so the build stays free of OpenSSL.
  * Each call runs on a current-thread Tokio runtime, because the application is synchronous.
  * The integrated (operating system) login is available on Windows only, through the client's Windows
    authentication.
  * On other systems an integrated login is refused with a message saying to use a server login.
* **`seized_store::sql_server`** holds the server side:
  * `Server`: the connection settings, or a connection string.
  * `test`: connect and run `SELECT 1`.
  * `create`: `CREATE DATABASE`, then the schema of the kind asked for:
    * parts: the `meta`, `objects`, `props` and `settings` tables of the file format;
    * dictionary: the tables of the dictionary file.
  * `ServerDb`: loads a document and writes committed units, with the file format's semantics on those tables.
    `PartsDb::open_server` makes a parts database session over it.
* **Settings.** The source and the connection details are user settings:
  * `user.parts.source`, which is file or server;
  * `user.parts.sql_server`, `user.parts.sql_catalog` and `user.parts.sql_user`;
  * `user.parts.sql_login`, which is integrated or server login.

  **Passwords are never stored.** The connection dialog and `SetPartsDataSource` put the password in the running
  application's memory for the session. A server login without one asks for it again.
* **Dictionaries** on a server are tested and created the same way. Editing them stays file-based: the dictionary
  keeps its SQLite-file storage, and a server dictionary is recorded in KNOWN-GAPS.
* **Cloud containers** (`DataSourceType` 3) are refused: they are a cloud service, which is Phase 12's.

## Consequences

* TLS uses rustls with the aws-lc-rs provider, which compiles C code. Builds for Windows need its toolchain
  (CMake, NASM).
* A team can share a parts database on its SQL Server with the same behaviour as a file one.
* No test reaches a real server here. The tests cover connection strings, the statements and the failure of an
  unreachable server. A wrong-password test needs a server and is left to manual verification.
