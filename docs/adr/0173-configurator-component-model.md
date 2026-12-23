# ADR-0173: Configurator component model

**Status:** accepted (2026-11-24) · **Spec:** ECC-002, ECC-003, ECC-007, ECC-008, ECF-001, ECF-002, ECT-011 (T11.2) ·
**Builds on:** ADR-0172 (model store)

## Context

A configurator library defines components as classes. A class inherits from one superclass, implements interfaces
and holds typed parameters. Some components are installed inside it, and placeholders take components chosen during
configuration. A project instantiates these classes (ECC-002, ECC-007, ECF-001).

Level components restrict which levels may nest in which, both in libraries and in projects (ECC-008, ECT-011). A
derived class may redefine an inherited parameter's formula, and an instance uses the most derived definition
(ECF-002).

Formulas come with T11.3. This task needs the object model that formulas will run on.

## Decision

* **Classes, parameters, installed components and placeholders are model objects.** They live under libraries and
  units (ADR-0172):
  * a `config_class` holds its name, its superclass, its interfaces, and for a level component its permitted child
    levels and a top-level flag;
  * a `config_parameter` under a class holds a name, a declared type, a comment and a formula;
  * a `config_installed` under a class names the class of a component installed there;
  * a `config_placeholder` under a class holds a name, a type and a multiplicity (`0..1`, `1..1`, `0..n` or `1..n`).
  * Classes are referred to by absolute name (`Lib.Motors.Motor`). A system type is referred to as
    `System.Library.Type`, for example `System.Base.MechatronicComponent`.
* **Inheritance is resolved when read, never copied.** A class's parameters are its own plus those of its
  superclasses, the nearest definition of a name winning. Renaming a parameter in a superclass therefore renames it
  in every derived class at once (ECC-002), and a redefined formula overrides the inherited one (ECF-002).
  Interfaces contribute required parameters and make a class a subtype of the interface. Cycles in the superclass
  chain are refused when the superclass is set.
* **Types and values.** Parameter types are `Boolean`, `Integer` (32-bit), `Real`, `String`, `List`, `Component`
  or a class name. A class name accepts an instance of that class or a subclass.
  * Values are a datum of their own: null, a Boolean, an integer, a real, a string, a list of data, or a component
    instance.
  * A datum is stored as JSON text. The project's `Value` has no list or component reference, and null must stay
    distinct from the empty string (ECC-003).
  * Until the formula language (T11.3) replaces it, a formula is a literal of its parameter's type.
* **Levels.** A class's level is its nearest ancestor (itself included) whose superclass is
  `System.Base.MechatronicComponent`.
  * The level's permitted child levels apply to installed components in a library and to instances in a project
    (ECC-008, ECT-011).
  * Since the permission is read through the level, every component derived from that level follows it.
  * Only a top-level class may be instantiated directly under a project's mechatronic root.
  * A class with no level (a discipline component) is not restricted.
* **Instances.** Instantiating a class in a project makes a `config_instance` naming its class. Its installed
  components are instantiated recursively, under it.
  * A component inserted into a placeholder records the placeholder's name. The insertion is refused when the
    component's class is not of the placeholder's type, or when the multiplicity's maximum is reached (ECC-007).
  * A parameter value set on an instance is a `config_value` under it, checked against the declared type (ECF-001).
  * Evaluation reads the instance's value, else the formula of the most derived class that defines the parameter.
  * Disablers come with the formula language, since they are formulas.

## Alternatives considered

* **Copying inherited parameters into derived classes** makes reading simple. But every rename or formula change in
  a superclass would then have to be pushed to all subclasses, and an override could not be told from a stale copy.
* **Storing values as the project `Value`** would need list and component variants added to a type the whole
  program uses, for the configurator's sake alone.
* **Level rules as rows of their own** (a level table). Keeping them on the level class makes them inherit with the
  class, as ECT-011 requires, with no separate lookup.
