# ADR-0289: Configurator models on the server

**Status:** accepted (2026-12-24) · **Spec:** ECM-002, ECC-025, ECA-058 (T14.26) · **Amends:** ADR-0149, ADR-0172

## Context

A configurator model is one `.sscm` file. Several authors sharing it had to pass the file round or merge exports in the
Team work view. ADR-0172 left the connection option of a model server refused until there was a server to hold a model.
The server has since kept parts databases as whole files in revisions (ADR-0149).

## Decision

* **The server keeps models as whole files in revisions**, by the same code as parts databases (`revisions.rs`): a
  change names the revision it is based on and is refused when the file has moved on. Users read, those who may upload
  change.
* **The program works on a copy** in the configuration folder (`server-models`). The formulas, the generators, undo and
  the unit of work need the whole model at hand and at once, so they are the same for a file and for a server's model.
* **Save writes the copy, then sends it.** When another member saved first, the two are merged against the revision the
  copy was based on: assemblies by the exchange's three-way merge (ADR-0184), everything outside them (settings of the
  model, users, roles) property by property. What both changed in an assembly is decided in the Team work view before the
  model is sent; of what both changed outside them the own value stays and the message log names it.
* **A copy that could not be sent is kept** and marked. It is opened again instead of the server's revision, and the next
  Save sends or merges it. Nothing is sent without a Save.
* **The address is `server://host/model`**, in the history and in the connection option, with `;mode=read-write` as for a
  file. The host must be the server the program is connected to in the data management window. An address in a settings
  file therefore never makes the program send its token to another host.

## Alternatives considered

* **A session on the server** that every edit goes through. Each formula evaluation would need the network, and every
  view would have to cope with a model changing under it.
* **Locking a model while it is open.** A forgotten lock stops the whole team, and most authors work in different
  libraries.
* **Whoever saves last wins.** It loses work without saying so.

## Consequences

* The whole file is transferred with each Save. Models are megabytes, not gigabytes.
* Changes of others arrive with the own next Save or by opening the model again, not while working.
* The workbench needs no connection to edit, only to open a model for the first time and to send it.
