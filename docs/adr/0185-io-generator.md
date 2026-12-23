# ADR-0185: The IO generator

**Status:** accepted (2026-11-30) · **Spec:** ECC-016, ECC-017, ECC-018 (T11.37); controller generation follows in
T11.38 · **Builds on:** ADR-0040 (the PLC model), ADR-0060 (PLC addressing), ADR-0173 (the component model),
ADR-0175 (schematic generation)

## Context

A configured machine knows its sensors and actuators; its controllers, bus couplers and terminals are components of
the configuration too. The IO generator gives every connection point of the terminals an address and connects every
sensor and actuator to a compatible point, without anyone choosing at configuration time. Company rules (address
schemes, reserve points, the order of terminals) must be expressible, and a manual choice must survive a later run
unless it is reset.

## Decision

* **Controller components are classes** deriving the Plc system library's `PlcCard`: controllers, couplers and
  terminals alike; the bus tree is the configuration tree below them.
* **A connection point is a parameter** whose type is a connection-point type: a class deriving `PlcAddress`
  (for example `L.DI24V`). Its value is the point's address, written by a formula on the terminal's start address
  (any company scheme) or assigned by the generator. A connection-point type says its direction with a parameter
  (`Direction`, `I` or `Q`, the name from the preferences).
* **A sensor or actuator connects through a parameter of the same type**; its value is the point it is connected
  to, written as the terminal's absolute name and the point's name (`Plant.PLC.T1.In3`).
* **Matching is one function**: a consumer takes a free point of its type (or a type deriving from it), on a
  terminal whose bus-type list holds its bus type (when it has one) and whose effective range holds its location
  (when the terminal has a range), the first in the configuration's order. The bus-type, range and location
  parameters are named in the preferences.
* **Addresses** a point has neither from a formula nor from a stored value are assigned per direction, bit by bit
  (`I0.0`, `I0.1`, …, eight bits to a byte), skipping addresses already taken; the start byte is a preference.
* **The actions:**
  * *update* keeps every address and connection that has a value (formula or stored), assigns the missing ones and
    replaces connections whose point is gone or disabled;
  * *overwrite* stores fresh addresses and connections for everything, over formulas too;
  * *reset* removes the stored addresses and connections, so only formula values remain;
  * *regenerate* is reset, then update.

  Each is one commit. Disabled terminals offer no points, so their addresses and connections vanish from the
  configuration's view and from generation.
* **Writing PLC cards and points** into the generated schematic goes through the macros: a terminal's window macro
  binds its PLC connection points' address properties to placeholder variables named like the point parameters, so
  generation (ADR-0175, ADR-0192) fills them like any value.

## Consequences

* A company scheme is a formula, not code; the generator only fills what formulas leave open.
* A manual address or connection is a stored value: update keeps it, reset removes it.
* The PLC model of the schematic stays derived (ADR-0040); nothing PLC-specific is stored in the configurator
  beyond parameter values.
