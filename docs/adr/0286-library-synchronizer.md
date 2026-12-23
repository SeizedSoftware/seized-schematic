# ADR-0286: A synchronizer for harness libraries kept apart from the master data

* Status: accepted
* Date: 2026-12-23
* Task: T14.25 (spec HLIB-024, HLIB-025, HLIB-066 for the setting, HLIB-023 for the link)
* Builds on: ADR-0153 (the library is the parts database), ADR-0095 (multi-user), ADR-0065 (modification stamps),
  ADR-0105 (SQL Server), ADR-0227 (services)

## Context

A harness library is a parts database (ADR-0153). Where the schematic and the harness side open the same database there
is nothing to synchronize, and that stays the recommended way. Some companies keep two all the same: a library the
harness team works in, and the company's parts database, which others own and which holds far more than harness parts.
For them the two have to be kept in step.

## Decision

### The link

* A library is **synchronizable** when its root names a master database (`parts_db.harness_master`, a location as in a
  connection file). Naming one also makes the library shared (HLIB-008), because the synchronizer writes to it while
  people work in it. A library without a link is its own master data and is never synchronized.
* Both sides are parts databases with the same properties, so nothing is mapped: a part is copied with everything under
  it. What a part names is brought along when the other side lacks it: categories, addresses, connection point and
  drilling patterns, free property definitions, materials and hatches. One that is there stays as it is; only parts are
  synchronized.
* Parts without a harness item type stay in the master database (HLIB-026). Drafts stay in the library until saved.

### What changed

* The library holds one **record** per synchronized part: its id on both sides and the modification stamp both had when
  they were last alike. Comparing the stamps with the record tells what was changed, and a part missing on one side what
  was deleted. A new pair is found by part number and variant; afterwards the ids count, so a renumbered part stays the
  same part.
* **The last change wins** when both sides changed. Deleting a part leaves no stamp, so a part deleted on one side and
  edited on the other is kept: the deletion was made without knowing of the edit, and a kept part can be deleted again.
* Two parts met for the first time with equal stamps but no record of each other take the master's data if neither was
  ever stamped, else they count as alike.
* Stamps are whole seconds. A part changed in the running second waits for the next pass, so an edit following in the
  same second cannot be missed.
* The copy keeps the ids below the part where they are free on the other side, so references by id stay valid.

### A pass

* A pass reads both databases, plans, and writes each part in a commit of its own, the target first and then the record.
  A pass that ends half way leaves parts that are alike without a record of it, which the next pass writes.
* A part another user has open is locked (HLIB-008) and waits. A part the other side's checks refuse is reported and
  tried again when one side changes; the others go on. A library that cannot be opened is reported and the next one is
  synchronized.
* Databases are only read again when they changed since the last pass.
* **One synchronizer per library**: a file library's synchronizer holds a lock file beside it, which the system frees
  when the process ends. On SQL Server it is a lease in the database that runs out. The others wait and try again with
  every interval.

### Three ways to run it

* The same runner (`seized_store::library_sync`) works on a thread of the application for the open library (the setting
  "Integrated synchronization with master data"), in the background as `seized-schematic --synchronizer`, and as a
  service, `seized-server synchronizer`. The last two take their libraries, interval and port from one file,
  `harness/synchronizer.toml` in the configuration directory.
* The **controller** is a window of the application. It talks to a background synchronizer over a port of this computer.
  Every request starts with a random key from the settings file, which only its owner can read, so other users of the
  computer and web pages cannot stop it.
* Every update goes to a log in the same directory, one JSON line each; the history shows the last 25.

### What the two sides say about each other

* Master data describe pins, wires and shields as function definitions, harness data as pins and cable content.
  `seized_core::harness_master` fills the side that is empty from the other one and never changes what is there. It runs
  when a part is saved, after a part comes from the master data, and as a batch action.
* A part's **3D macro** comes into its 3D window by itself the first time the window opens, afterwards only by command,
  because the window may have been worked on. The background synchronizer does not import it: where macros lie is a
  setting of the application. What the macro brought is marked, and the next import replaces only that. The connection
  point pattern is applied by command, the macro's own before the one the part names.
* **Categories** are data of the part here and travel with it, so a synchronized library's parts may be filed by hand
  too. Parts that have none are filed by *Reload categories* under type and supplier, else the manufacturer. The spec
  names both trees in different places; the supplier is what the external numbers are asked for first.

## Alternatives considered

* **A change journal** instead of comparing stamps: exact, but both databases would have to write it, and edits made by
  other versions or imports would be missed.
* **Ids alone, without records**: the same part made on both sides has two ids, and a missing part could be new or
  deleted.
* **A general message queue or replication**: neither SQLite files on a share nor the servers people have offer one.

## Consequences

* Both databases are held in memory during a pass, as everywhere else in the program.
* Edits to the same part made on both sides within one interval lose the earlier one, as the spec asks.
* The master database is not multi-user in the sense of ADR-0095. A parts editor open while a synchronizer writes to it
  shows the old state until it is opened again; the integrated synchronizer tells its own application what it changed.
* A password for SQL Server is never stored, so background and service reach server databases with Windows
  authentication only.
