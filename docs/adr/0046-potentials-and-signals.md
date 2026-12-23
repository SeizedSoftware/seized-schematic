# ADR-0046: Potentials, signals, busbars and splicers

**Status:** accepted (2026-11-10) · **Spec:** CON-001, CON-002, CON-009, CON-011…013, CON-028, CON-041, CON-048…051,
GED-051 · **Builds on:** ADR-0037, ADR-0042, ADR-0043 (connection properties), ADR-0045 (interruption points)

## Context

Potentials and signals carry electrical meaning across a project: a potential (L1 at 230 V, 50 Hz) is defined by
potential definition points on lines or potential connection points at line ends (CON-048, CON-049); a signal is a
named part of it. Connections receive the potential's name, signal, type, value, frequency and counter potentials,
and the potential's connection data defaults rank between the project defaults and the connection definition points
(CON-028). Potentials pass through busbar devices (CON-012), splicers and line connectors (CON-013) and through the
potential transfer of a function's connection point logic; signals stop at functions with signal isolation. The spec
says potential data reach connections only through a project-wide update (CON-050).

## Decision

* **Two dynamic symbols in one class.** Symbols 9 (*Potential definition point*, on a line, like a connection
  definition point) and 10 (*Potential connection point*, one point ending a line, like an interruption point) of the
  special library, placed as objects of class `potential_definition_point`. Its keys: potential name, signal name,
  type, value, frequency, counter potentials, plus the connection data a potential may default (the connection's keys
  except those only a connection definition point gives). A point with only a signal name defines that name as a
  potential; with both, a signal of an existing potential (the dialog refuses an unknown one).
* **Logical connection symbols are functions.** Busbar connection points, connection splicers and line connectors
  have function definitions in the library (FDEF); the starter library gains their symbols (39–44): busbar points on a
  bar, splicers and line connectors with their points at the centre like junctions. Connections end at them like at
  any function.
* **Potentials are nets of connection points** (`potential::assign`): union over every connection with both ends,
  every point of a net-connecting function, the points a function's logic transfers the potential to (by
  designation), and all points of a busbar device (its first main point's potential). Signals: the same without the
  unions through functions with signal isolation (busbar: the main function's isolation cuts all auxiliary ones).
  Definitions attach where the update finds them: potential definition points on the courses of placed connections,
  potential connection points as open ends reached from function points. Per net the graphically first definition
  wins per value (page order, then higher, then further left); differing values of one potential are conflicts for
  the check runs of Phase 5. Without a defined type, the connection points' logic gives it.
* **Project-wide only.** `potential::update` writes every connection's potential data and resolves a placed
  connection's data again with the potential and signal layers, from the connection definition points the page update
  stored on it (`connection_definition_point_ids`). It runs with a manual update of the whole project (or Shift) as
  part of the same undo step, and with Reorganize. The page update keeps the names a connection was given and uses
  them, and a potential definition point on its own course, as layers: the data stay consistent between
  project-wide updates.
* **Continuous connections** (CON-013): a function's `continuous_connection_points` (`1-2;3-4`) join the two
  connections meeting at such a pair into one between their outer ends (`connection::derive`, repeatedly for chains).
* **Lines** (CON-001, CON-041): the scene draws a line with its connection's stored format (definition points and
  potential), else with the layer of its potential type (seven new standard layers, like the general one until changed),
  else on the connections layer; only the page's own part of a connection spanning pages
  (`connection::page_courses`).
* **Tracking** (CON-050) highlights, while its command runs, the lines of every connection whose stored potential (or
  signal) is the clicked one's. **Carrying designations** (CON-009): with the user setting on, a designation changed by
  hand in a dialog is offered to the other connections of its signal (else potential).

## Alternatives considered

* *Potentials computed on every edit:* every edit would scan the whole project; the spec limits potential data to
  project-wide updates.
* *A potential connection point as a function:* the function definitions follow the spec's tables, which have none;
  as an open end it gives its net a potential without inventing a target.

## Consequences

* Reports, numbering and checks read potentials from connections. Nets proper (net definition points) and piping
  definitions take their places in the layers with Phase 7.
* Remainders: conflict and type-mismatch messages (Phase 5), the numbering group of busbar connections and extra
  definition points from numbering (T4.13), PLC tracking through splicers (T4.24), parts of busbars and splicers
  (Phase 5), the highlight colours per kind (Phase 6), the navigator's filters, Place and table editing, and the
  Connection graphic tab and default symbol of potential definition points (T4.27), nets and fluid layers (Phase 7).
