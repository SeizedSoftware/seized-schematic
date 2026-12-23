# ADR-0149: Cloud parts databases and master data

* Status: accepted
* Date: 2026-11-21
* Task: T9.10 (spec CLD-038, CLD-039, CLD-040, PART-038, MD-004, MD-006; PART-002 for the cloud source)
* Builds on: ADR-0146 (online services), ADR-0148 (project storage), ADR-0064 (parts database file)

## Context

The organization keeps parts databases and master data on the server (ADR-0146). The desktop client works on a local
copy and synchronizes. The spec asks for the following.

* Parts databases (CLD-038, PART-038):
  * created online or uploaded from a local file;
  * chosen as the desktop's parts source, which builds a local copy on first selection;
  * checked at program start and when parts management opens and closes, with a prompt when the cloud has newer data
    or the local copy has changes;
  * synchronization always runs from the client and may overwrite.
* Parts edited in the server (CLD-039): create with a required number, delete, change properties, set accessories,
  with an accessory refusing accessories of its own.
* Master data (CLD-040, MD-004, MD-006):
  * a local directory scheme is uploaded as a cloud scheme named with a cloud suffix;
  * the upload is refused when a directory is a network (UNC) path or lies outside the master data root;
  * a later upload adds and overwrites but never deletes;
  * a download mirrors the cloud scheme into a local cloud-data directory;
  * a synchronization dialog compares both sides by name (case-insensitive) with a status per item, filters, and
    transfers chosen items either way;
  * "Upload from directory settings" stores at the top level.

What we already have:

* a parts database is one SQLite file of the project schema (ADR-0064);
* the server stores content as SHA-256 blobs with streamed transfers (ADR-0148);
* the parts session's rules already refuse an accessory with accessories (ADR-0071).

## Decision

### Parts databases: whole-file revisions

* A cloud parts database is a server row: name, description, a **revision** number, and the blob of the database file
  at that revision.
  * Every change on the server, whether an upload or an edit through the API, makes a new revision.
  * The server never merges.
* Creating one online builds an empty parts database with `seized_store::parts_store::PartsDb::create`. Uploading
  replaces the content; `PartsDb::open` must accept the file, so only parts databases are stored.
* Uploads name the revision they are based on (`?base=N`). If the server has moved on, it answers 409 with its
  revision. The client then asks whether to overwrite, and sends the current revision as the base. This makes
  "can overwrite" a choice and never an accident.
* Downloads name the revision expected (`?revision=N`), so the file and its revision always agree.
* **Server-side part editing** (CLD-039) opens a copy of the current revision with `PartsDb`. It commits through the
  parts session, so every rule of the desktop editor applies, including accessories refusing accessories. Then it
  stores the result as the next revision. Property values are sent as text and read with the property's own parser
  (`props::parse_value`).
* The desktop keeps the local copy in its configuration directory as `cloud/parts/<id>.spdb`, beside a record of the
  revision and the SHA-256 it was synchronized at:
  * the cloud is newer when the server's revision is above the recorded one;
  * the copy has local changes when its hash differs from the recorded one;
  * both together is a conflict, and the prompt offers download (local changes lost) or upload (cloud changes lost).
* The parts source gains a third kind, **cloud** (PART-002, `SetPartsDataSource` `DataSourceType` 3). The parts
  database opened is then the local copy. The check runs at start and when the parts editor opens and closes.
* A database created online is not selected locally (CLD-038).

### Master data schemes: path maps

* A cloud master data scheme is a server row (its name with the suffix ` (cloud)`) and a map from relative path to
  blob, with each file's modification time. Folders are implied by the paths.
* Upload from the directory settings (MD-004):
  * the local scheme's master data directories (templates, symbols, forms, plot frames; never projects) must be local
    paths below the master data root, the common folder they share; a UNC or `//` path is refused;
  * every file below them goes up under `<category>/…` at the top level of the cloud scheme (CLD-040), whatever folder
    is chosen elsewhere;
  * existing paths are overwritten, missing ones added, nothing deleted.
* Download mirrors a cloud scheme into `cloud/masterdata/<scheme>/` in the configuration directory. That copy becomes
  a write-protected directory scheme, so the mirror's structure stays the cloud's.
* The synchronization dialog (MD-006) compares the local mirror with the cloud by name, case-insensitively, using file
  hashes and modification times:
  * status values are newer, older, identical, only here, and only in the cloud;
  * the filters are those of MD-006;
  * transfers go file by file, either way, and a transferred file is identical afterwards.

### Shared pieces

* Both use the blob store and streamed transfers of ADR-0148.
* Who may change what: creating and uploading parts databases and schemes needs the Upload operation's role (Designer
  or Admin); every member reads (CLD-040: visible to all members).

## Consequences

* A synchronization moves the whole parts database file. Parts databases are tens of megabytes, which this handles
  well, and whole files rule out half-applied merges. The cost is that concurrent edits are resolved by choosing a
  side, never merged; KNOWN-GAPS records it.
* The server depends on the parts database code it already links (`seized-store`), so server edits obey the editor's
  rules exactly.
* Synchronizing at start or around the editor runs only when the user has chosen a cloud source or a cloud scheme;
  nothing reaches the network otherwise.
