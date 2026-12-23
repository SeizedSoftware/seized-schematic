# ADR-0188: Parameter definitions, validity and the type catalogue

**Status:** accepted (2026-11-24) · **Spec:** ECM-012, ECM-013, ECM-015, ECM-016 (T11.12) · **Amends:** ADR-0173
(component model), ADR-0174 (formulas)

## Context

ADR-0173 put each parameter under the class that declares it, with a name, a type, a comment and a formula. The spec
also wants parameters *defined once per library* and attached to many components (ECM-012), so that a parameter
means the same everywhere (ECM-016).

A definition carries:
* a type;
* a validity formula with a warning text: a failing value is shown yellow and logged;
* a list of selection values;
* a standardized flag.

The type catalogue adds collection types with literal syntax: `Set{…}` keeps one of each value, while `Bag{…}` and
`List{…}` keep duplicates. It also adds maps and `Pair`, plus PLC types with value ranges (`USINT` 0..255, ECM-015).

Project components may carry formulas as well as fixed values. A working project formula can be moved to the library
component, which leaves the project value empty and derived from the default again (ECM-016).

## Decision

* **Parameter definitions are model objects.** A `config_param_def` lives in a library or a unit and holds:
  * a name, a type and a comment;
  * a validity formula and its warning text;
  * selection values, one literal per line;
  * a standardized flag.

  Attaching a definition to a class creates that class's `config_parameter` with the definition's name, a reference
  to the definition, and the class's default formula.
  * The type, comment, validity and selection values are read *through* the reference when needed. Changing the
    definition therefore changes every component that uses it.
  * A class-local parameter (ADR-0173) keeps its own type and has no validity or selection values. Both kinds are
    read through one accessor, so nothing else has to tell them apart.
* **Validity is a check, not a refusal.**
  * The validity formula is evaluated with `value` bound to the parameter's result.
  * `false` gives the definition's warning, which the workbench shows in the warning colour next to the value and
    adds to its log.
  * The value itself stands, as the spec's yellow result implies.
  * Selection values, unlike validity, *restrict* what may be set. A value outside the list is refused when it is set.
* **Collections are datum variants.**
  * New variants: `Set`, `Bag`, `Pair` and `Map` with a map kind (`Map`, `OrderedMap`, `BidiMap`). `List` keeps its
    variant.
  * The parser reads `Name{…}` as a constructor (`List`, `Set`, `Bag`, `Pair`, `Map`, `OrderedMap`, `BidiMap`).
  * A `Set` keeps the first of equal values in the order written, so results are deterministic.
  * Maps take `Pair`s. A repeated key replaces the earlier entry. A `BidiMap` with a repeated value is an error.
  * Data are still stored as JSON (ADR-0173). The new variants extend the format without changing the existing ones.
* **PLC types are named ranges over the existing numbers.**
  * Covered: `BOOL`, `BYTE`, `WORD`, `DWORD`, `LWORD`, `SINT`, `INT`, `DINT`, `USINT`, `UINT`, `UDINT`, `ULINT`,
    `REAL`, `LREAL`, `CHAR`, and `STRING` (at most 254 characters).
  * Literals may be written in IEC notation (`16#FF`, `2#1010`).
  * A whole number that does not fit the 32-bit Integer is held as a Real. It is exact up to 2^53, which the full
    `ULINT`/`LWORD` range exceeds (KNOWN-GAPS).
  * The date, time, address and data-block types are accepted as strings until their formats are built.
* **Project values may be formulas.**
  * A value written with `=` on a project component is stored as the component's formula. The mechanism is the same
    as for a value taken from its installed component, and a fixed value takes precedence over it.
  * *Move formula to library component* does the following:
    * It writes the component's formula, or its fixed value as a literal, into its class's parameter. When the
      parameter is inherited, the class gets its own redefinition (ADR-0173).
    * It then clears the project value, so the result derives from the default again.

## Alternatives considered

* **Copying the definition's attributes into each attached parameter.** Reading would be simpler, but editing a
  definition would then need a sweep over every class, and a missed copy would silently give two meanings to one
  name. That is the failure ECM-016 exists to prevent.
* **Wider integers (`i64`) for every Integer.** The spec defines Integer as 32-bit, and formulas compare and overflow
  on that width. Widening it would change the meaning of existing formulas in order to serve two PLC types.
