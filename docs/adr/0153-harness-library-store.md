# ADR-0153: The harness component library is the parts database

* Status: accepted
* Date: 2026-11-23
* Task: T10.1 (spec HLIB-003, HLIB-005 … HLIB-007; HLIB-026 and HWS-045 for the type mapping)
* Builds on: ADR-0001 (generic object store), ADR-0002 (property registry), ADR-0005 (settings layers), ADR-0064
  (parts database), ADR-0105 (SQL Server databases)

## Context

The harness module needs a component library: connectors, wires, cables, terminals, seals, surface protections and
the other harness item types, organised in a user-defined category tree, reached through connection files, optionally
password protected (HLIB-005 … HLIB-007).

The spec's own product keeps that library separate from the electrical master data and copies parts between the two
with a synchronizer (HLIB-023 … HLIB-031): a background service, a controller, mapping tables and last-change-wins
conflicts. We already have a parts database (ADR-0064) holding every part the schematic side places, in a file or on
SQL Server (ADR-0105).

## Decision

### One store

* A **harness library is a parts database**: a `.spdb` file or an SQL Server database, the same `Document` of
  `part` objects under a `parts_database` root. A schematic project and a harness project read the same parts; there
  is nothing to synchronize, so the synchronizer (HLIB-024, HLIB-025) is not built.
* A part takes part in the harness library through its **harness item type** (`part.harness_type`, one of the
  types of HPRT-001: connector, wire, cable, terminal, …), stored on the part. Harness data the item types need (pins,
  the 3D and 2D windows, type-specific properties) are properties and child objects of the part variant (ADR-0154,
  ADR-0160).

### The item type and the classification

* The **mapping table** of HLIB-026 lives once in `seized_core::harness_library`. It maps an item type to its default
  classification (generic group, product group, subgroup), and a classification to the item type it implies. The
  library editor writes the default classification when a part is created with a type; the parts editor shows the
  type implied by a classification.
* The item type is **stored, not derived**, when it is set: the table is not one to one. Several item types share a
  classification (user-defined accessory, label, crimp applicator, cavity plug and seals all map to mechanics /
  undefined), and a connector and a connector housing differ only by subgroup. A part without a stored type takes the
  type its classification implies.
* Where the spec lists a classification as unsupported but HPRT-001 has an item type for it (hook-up, lock system,
  cable duct), the classification maps to that type.
* A classification without a harness counterpart (busbar systems, cable source and target parts, plug accessories
  and labels, routing paths and points, user-defined rails, loose routing accessories, every fluid and process
  classification) makes the part **unsupported**: the library view lists it read-only and never exports it (HLIB-026).

### Categories

* The **category tree** is stored on the database root as one internal property, a JSON list of categories with a
  path and an item type. Each category holds parts of **one item type** (HLIB-005): a part's category is a property
  of the part (`part.harness_category`), and assigning a part to a category of another type is refused by the
  session's rules, like the other part checks (ADR-0064).
* Renaming a category to the name of a sibling **merges** the two: the parts move, the tree keeps one node.

### Connections

* A **connection** is a small TOML file naming the provider (`file` or `sql_server`), the location (the file path, or
  server, database and authentication mode) and the library's name. Connection files live in the per-version
  connections directory below the user's configuration directory (`harness/connections/<major version>/`), where the
  open dialog lists them and the command line accepts their path (HLIB-007).
* A connection file is written when a library is created and when a library is opened by its database file for the
  first time on this machine (HLIB-005).
* SQL Server passwords are never written to a connection file: "remember password" keeps them in the operating
  system's credential store where ADR-0105 already does, and nowhere otherwise.

### The library password

* A file library may carry a **password**, stored on the root as a salted SHA-256 hash (`parts_db.harness_password`,
  internal) and checked when the library is opened in the harness module. It is an access gate between colleagues,
  not encryption: anyone with the file can read it with SQLite. The library editor says so where the password is set.
* "Remember password" stores the hash's verification result for that connection in the user settings, never the
  password.

### One library, one flavour

* The harness module keeps **one library open** (HLIB-007); opening another offers to save the current one first.
* The cable-assembly flavour (HLIB-003, HPRJ-088) uses the same library store: there is no flavour flag in the file,
  so a library made in either flavour opens in the other.

### What the creation wizard does not ask

* The spec's wizard asks whether to link the new library to a master-data link file (HLIB-006, HLIB-074). Here the
  library is the master data, so there is no link to make; the step is left out.
* A database created by the schematic side needs no extra harness tables: harness data are ordinary objects of the
  same schema. "Add harness tables" becomes "use this parts database as a harness library", which only writes the
  connection file.

## Alternatives considered

* **A separate harness library store with a synchronizer** (the spec's model): two copies of every part, a service
  process to keep them in step, conflict rules, and mapping tables applied on every copy. Rejected: the shared store
  gives the same reach with none of that.
* **Deriving the item type from the classification only**: no extra property, but the mapping is many to one (see
  above), so several item types could never be told apart.
* **Categories as product groups**: the spec's categories are user-defined trees; product groups are a fixed
  classification. They answer different questions.

## Consequences

* The harness module and the parts editor edit the same parts; a part's harness data are visible to both.
* A library whose master data are in another database is kept in step by the synchronizer of ADR-0286; the type and
  property mapping is built as a view of the shared parts (T10.79, T10.80).
* The password does not protect the file's contents; KNOWN-GAPS says so.
