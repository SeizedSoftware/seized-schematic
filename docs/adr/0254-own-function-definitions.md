# ADR-0254: Function definitions of a user

**Status:** accepted (2026-12-23) · **Spec:** FDEF-002, FUN-004, FUN-012 (T14.14) · **Changes:** ADR-0018, which said
that users cannot add definitions

## Context

FDEF-002 lets users extend the taxonomy with categories, groups and definitions of their own, stored in the project or in
a user library, which never overwrite shipped entries. ADR-0018 closed the library and lets a project store only the
definition's key, so that a later release improves existing projects. The key of an own definition would mean nothing on
another computer, or something else in another project.

`function_definitions::library()` is asked in about 200 places, many without a document at hand: symbols, parts, reports,
background threads, the servers.

## Decision

* **The key says what the definition is.** An own definition is one text (JSON). Its key is the path of its group, its
  name, `~`, an identity that survives edits, `.` and a digest of the text. The same key is the same definition
  everywhere, so all of them can stand in one table for the whole program, which `Library::get` asks after the delivered
  ones. An entry never changes. Two projects with different versions of a definition do not disturb each other, and
  neither do two customers of one server.
* **The text travels with the key.** A document holds a definition as an object `function_definition`. Inserting that
  object registers the text; the session adds the object in the same step in which something first uses the key. That
  covers projects, parts databases, project exchange files and everything that is pasted or placed. Macro files get the
  object, symbols have the text in their file (`own_definition`), and parts packages an element `function-definition`.
* **An edit makes a new key** and `own_definitions::replace` puts it in the place of the old one, in functions,
  connections, function templates and symbols of the project. The number of connection points stays while the definition
  is in use, because placed symbols show them.
* **Versions.** A project has one version of a definition: placing something with another version, with as many points,
  takes the project's. Comparing a part's template with a function asks for the identity only (`own_definitions::same`),
  so parts keep fitting after an edit. Identifier sets are stored under the key without the digest.
* **User library.** `function_definitions.toml` in the folder of the symbol libraries, so that it is shared with them. It
  is read again before each change and is not written over when it cannot be read. Changing it needs the right to edit
  master data.
* **What can be added.** Categories, groups and definitions, under the delivered trades and areas. A category or group
  exists through its definitions. A name that is there already joins the delivered group; the definition's key stays its
  own.

## Consequences

* The table keeps every definition seen until the program ends. Definitions are small, and one text is at most 256 KiB.
* Code that looks for a delivered definition by its attributes keeps iterating `library().definitions`; lists for users
  come from `AppState::offered_definitions` or `own_definitions::in_document`.

## Alternatives considered

* *Asking the document for its library:* the clean way on paper, but functions, symbols and templates are read in many
  places that have no document, and parts and symbol files would still need their own copies.
* *A fixed key with changing content:* two open projects with different versions would fight over it.
