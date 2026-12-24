# ADR-0183: Data and media sources

**Status:** accepted (2026-11-30) · **Spec:** ECM-025, ECM-026, ECF-028, ECA-025, ECA-062, ECM-027, ECF-039 (T11.25) ·
**Builds on:** ADR-0105 (SQL Server through tiberius), ADR-0174 (formulas), T11.23's formula host

## Context

Formulas read data from outside the model: CSV files, SQLite files, PostgreSQL and SQL Server databases. They also
use images, chosen per component class through image registers that other libraries can extend.

The core has no files, databases or network: those belong to the store and the application. Formulas already reach
the application through `config_formula::Host` (T11.23).

## Decision

* **Data sources are library objects** (`config_data_source`) of four kinds:
  * `csv`: a file with a separator, a line-comment character and a header line;
  * `sqlite`: a file;
  * `postgres` and `sqlserver`: a connection URL, a user and a default table.

  A file source names its file like a discipline resource: relative to the model file, or absolute.
* **Passwords are never stored in the model.** They come from the environment, like every other override (below).
  The spec's encrypted password field would put a recoverable secret into a file that is exchanged and published
  (ADR-0184).
* **Queries go through the host.**
  * A formula calls `content()`, `content(table)`, `perform(sql)`, `propertyNames(sql)` or `isAvailable()` on a
    data source.
  * The core turns the call into a request carrying the source's settings and hands it to `Host::query`.
  * The host returns rows. The process host answers CSV itself (plain text); the application's host also answers
    SQLite, PostgreSQL and SQL Server through `seized-store`.
* **Rows are ordered maps** from column name to value. `row.Name`, `row.value('Name')`, `row.property('Name')` and
  `row.propertyNames` work through the map methods.
  * A property name on a list of rows collects it from each row, as OCL navigation does
    (`content().select(x|x.Name='P1').Customer.first`).
  * Values are text unless the source asks to convert types; then integers, reals and Booleans are recognised.
* **SQL is passed through unchanged**, so each server's identifier rules apply as the spec documents them. For
  example, PostgreSQL folds unquoted names to lower case.
* **One connection pool per source** (`seized_store::pool`), with the spec's settings as user settings:
  * initial size, minimum and maximum size, growth increment;
  * maximum idle time and maximum connection age;
  * connection attempts and the pause between them.

  A caller asking while every connection is in use waits until one is returned. At the maximum the pool grows no
  further.
* **Overrides from the environment** (ECA-062). `SEIZED_CONFIG_<path>_<FIELD>` overrides a source's settings, where:
  * `<path>` is the source's absolute name with `.` written as `_`, in upper case;
  * `<FIELD>` is `URL`, `USER`, `PASSWORD` or `TABLE`.

  Startup options (T11.58) will map to the same names.
* **Images are library objects** (`config_image`) holding a file, relative to the model or absolute.
  * **Image registers** map classes to a library image and optionally a project image.
  * **Register extensions** add assignments to a register. They are searched before the register itself, but only
    those in libraries visible from the asking object.
  * A lookup walks from the key's class up its superclasses.
* **An image value** in a formula is an ordered map that records the image and its transformations: rotation,
  scale, flips and disabled. `rotate90`, `rotate180`, `rotate270`, `scale`, `flipH`, `flipV` and `disable` return a
  new value. Whoever draws the image applies the transformations: the form UI (T11.46) and generated pages. A value
  is never re-encoded in the model.

## Consequences

* A source's password is set where the program runs, never in the model: in a job server's environment, a desktop's
  shell, or later a startup file.
* SQL Server and PostgreSQL are tested only when a server URL is given in the environment, as the Phase 11 plan
  says. CSV and SQLite are tested always.

## Alternatives considered

* **Rows as components.** They would have needed object ids and a home in the document for data that is not part of
  the model.
* **Applying image transformations when the formula runs.** That would mean decoding and re-encoding pixels on every
  evaluation, for values that are often only compared or passed on.

## Amended 2026-12-24: SQL Server values (T14.34)

The first run against a real SQL Server showed that dates, times, XML and binary values came as the driver's debug text,
also for NULL, whole decimals with `.0`, an empty result without its columns, and that the source's user and password were
ignored. They now come as from the other databases: dates as `2026-12-24 10:20:30`, binary values as `<binary>`. A
user given next to a connection string logs in instead of the string's own.

## Amended 2026-12-24: passwords, Java drivers, files in the model (T14.26)

* **A password may be stored in the model, encrypted.** The spec asks for it, and the objection above was a recoverable
  secret in a file that is handed on. The key is therefore never in the model: each installation makes its own
  (`configurator.key` in the settings folder, readable by its owner only), and `SEIZED_CONFIG_KEY` replaces it where
  several computers or a job server share models. The value is encrypted and authenticated (XChaCha20-Poly1305). Without
  the right key the program says so and asks for the password; the environment still wins over what is stored. A
  formula's `systemProperty` does not give out these variables.
* **Startup options** name the same overrides: `-Dconfigurator.source.<absolute name>.<url|user|password|table>=…`.
* **Oracle, Java DB and everything else with a Java driver** are one kind, `java`, with a JDBC URL as the spec writes it.
  * A small Java program runs beside ours, with the driver the user has, and answers queries over its standard input and
    output. Neither the drivers nor Java are ours to deliver, and the program needs no build step: Java 11 and later
    run it from its source text, which takes a development kit.
  * The alternatives were a native client per database (Oracle's needs its own installed libraries, Java DB has none) and
    ODBC (a library linked into the program, missing on many Linux and macOS computers).
* **Office database documents** (`office`) are read through the same program with the HSQLDB driver the office suite
  brings, or one named. Each connection unpacks a copy, so the document is never written and may be open elsewhere. A
  document whose embedded database is Firebird is refused with that reason.
* **Every kind is pooled**, SQL Server and Java too. A connection whose query failed is closed rather than given back,
  because it may be what is broken. A file's pool is known by the file's date as well: a file saved anew is read anew.
* **Files can be in the model.** File sources and images are internalized and externalized like a discipline's
  resources, and "Create model from resources" makes them from a folder. An internal file is edited as a copy
  that is taken over when its editor says so.
* **CSV files** have an encoding. Bytes it does not know are an error that names the encoding, not question marks.
* **Of several register extensions** the context's own library comes first, then the order of its imports.
* **A disabled image** is drawn in shades of grey.

Java DB and HSQLDB were run for real, Oracle was not: there was no server.

## Amendment 2026-12-24: the parts database of the model (T14.26)

* **Server and catalog in the model variables** open that SQL Server database for everything the configurator reads
  from parts, instead of the program's own. The user's password is a variable of a kind of its own: encrypted with the
  installation's key, never shown and left out of exports. `SEIZED_PARTS_DB_PASSWORD` wins over it.
* **The parts mapping file synchronizes into SQL Server** as well, in one transaction.
* **Archives** take pictures from a file or a map of `src` and `dest`. The macro box, variant, representation type and
  insertion point of an archived macro come from parameters. They and repeated instructions go below the project's
  output folder, each run into a numbered folder of its own.
