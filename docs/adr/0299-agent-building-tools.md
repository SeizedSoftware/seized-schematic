# ADR-0299: Tools an agent builds with

**Status:** accepted (2026-12-24) · **Spec:** MCP-004, MCP-005, MCP-012, MCP-014 (T14.29) · **Amends:** ADR-0201, ADR-0202,
ADR-0207

## Context

An agent could place symbols and texts and edit properties. Macros, connections, parts, cables, terminals and numbering were
reached through the program's actions, whose parameters are texts and which work on the user's selection. A dry run rolled back
the project but left the user's recent symbols and selection changed. Reading a device did not say what it is rated for, since that is
its part's property, and conditions compared display texts only.

## Decision

* **One tool per thing a user builds** (`mcp_build.rs`), running the code of the dialog or drawing tool it stands for, so numbering,
  protection and working sections hold for agents too. Each answers what it made, with ids.
* **A place is a page and a point, or an offset from an object.** Placed objects answer their connection points with position and
  direction: an agent aligns the next symbol by them, since points facing each other connect by themselves.
* **Connecting has two forms, as in the editor**: symbols and connection symbols whose lines generate the connection, or an
  unplaced connection between two points. Disconnecting deletes an unplaced connection and interrupts the line of a placed one.
* **The user's view is borrowed, not taken.** A tool that needs a selection puts the user's back. A dry run also puts back recent
  symbols, retained variants and the last macro. A dry run of a batch runs a call a frame like the batch, with progress and
  cancellation.
* **A number may carry its unit apart** (`unit`), parsed by the property grid's code.
* **Conditions compare numbers** with units (`at_least: "16 A"`). A `part.` key of a function reads its parts. An operand that is no
  number is an error, not an empty list.
* **Resources for parts, the configurator model and a library's symbols.** A project's copy of a symbol library keeps the
  library's description. Object URIs take the spec's form, `seized://project/object/{id}`.
* **Every curated tool has a conformance check.** A test names those that neither the suite nor a recorded session calls. The
  second session wires a cabinet with two motor starters from delivered macros and sample parts, over both transports.

## Consequences

The recorded session found faults that users had too, fixed with it: a cable part whose conductors name a potential could not be
assigned to placed connections; unplaced connections could not be added to a cable, and lost it when the cable was renamed or
numbered; a cable of a delivered macro kept the function it was drawn in. The sample parts now have rated currents, and the
sample cable its conductors.
