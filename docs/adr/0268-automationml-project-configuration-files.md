# ADR-0268: PLC exchange files after the published recommendation, checked against the schema

**Status:** accepted (2026-12-23) · **Spec:** SYS-013, PLC-041, PLC-044, PLC-046, PLC-024, NEWS-016 (T14.19) ·
**Amends:** ADR-0144 (its section *AutomationML*) · **Builds on:** ADR-0142 (AutomationML in `seized-io`)

## Context

ADR-0144 chose AutomationML after the application recommendation *automation project configuration* (AR APC) for the
exchange with PLC engineering tools. The writer then used a layout of its own: element and role names that no published
library has, in a CAEX 3.0 skeleton. Our own reader took such a file, so the round trip was tested, but no other program
had a reason to.

AutomationML e.V. publishes the CAEX schema under the MIT licence and the role and interface classes of the
recommendation. The recommendation's versions 1.0 to 1.4 use CAEX 2.15.

## Decision

* **CAEX 2.15, with the recommendation's classes.** Every element has a role of
  `AutomationProjectConfigurationRoleClassLib`, every interface a class of
  `AutomationProjectConfigurationInterfaceClassLib`. The two libraries are written into the file (`library.xml`), as CAEX
  resolves class paths inside one.
  * A project holds a device per station, a device its racks, modules and submodules as device items.
  * A module has a channel per I/O point. A CPU has the tag tables, and a tag is linked to its channel.
  * An interface has nodes and ports. Nodes are linked to subnets and I/O systems, ports to each other.
* **What the recommendation cannot say is in one attribute named `SeizedSchematic`:** the exact spelling of a device tag,
  connection point designations, the precise bus system, drives, terminal strips. Other tools skip an attribute they do not
  know. Where both say something, the recommendation's value counts, because another tool may have changed it.
* **The files are validated in CI** against the published `CAEX_ClassModel_V2.15.xsd` with `xmllint`, in every format
  version with all options on and off. The schema lies in `crates/seized-io/tests/caex` with its licence. A second test
  checks what a schema cannot: every class path and attribute the file uses exists in the libraries it carries, and every
  internal link has two ends.
* **The old layout is not read any more.** No release wrote it.

## Consequences

* The reader takes files other tools write, without our attribute. Device tags then come from the IEC 81346 designations
  or the element name.
* A valid file is not proof that a vendor's tool imports it. That trial is T14.35. Two readings of the recommendation are
  ours until then: the name of the extension library for Ethernet interfaces, which follows the recommendation's naming
  pattern, and extension roles given as an additional supported role.
* The schema test is ignored by default, since not every machine has `xmllint`. CI runs it on Linux.
