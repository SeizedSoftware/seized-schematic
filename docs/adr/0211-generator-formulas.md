# ADR-0211: The project generator's formula language

**Status:** accepted (2026-12-02) · **Spec:** BLD-019…021 (T12.2); BLD-010…017 use it · **Amended by:** ADR-0297 (errors shown while typing) · **Builds on:** ADR-0210

## Context

Generator libraries express their rules (whether a macro is generated, where it goes, which page it lands on, which
questions are asked) as formulas over configuration variables. The spec fixes the notation (BLD-020); it is not the
Phase 11 configurator's (`$Param`, typed datums, collections), and its users are not programmers.

## Decision

* **A small language of its own** (`seized_core::bld_formula`): a formula starts with `=`; values are integers,
  floating-point numbers, texts in single quotes and booleans; `+ - * /` (an integer division that does not come out
  even gives a float), `+` joins texts with anything, comparisons `== != < <= > >=` (values of different kinds are
  simply unequal), `not and or xor` with `! && ||`, `if C then A else B endif` and `C ? A : B`, parentheses, and
  comments after the `=`. Precedence, lowest first: `?:`, `or`, `xor`, `and`, comparisons, `+ -`, `* /`, unary.
  `and` and `or` stop early. Errors name what is wrong (an unknown variable, a missing `else`, division by zero).
* **Variables are read by bare name** through a lookup the caller gives. Built-in names are reserved:
  `ElementIndex` (BLD-012) and `InstanceIndex`, `InstanceCount`, `InstanceFirst`, `InstanceLast`, `InstanceEven`,
  `InstanceOdd` (BLD-017).
* **Configuration variables** (`seized_core::bld_vars`) carry a name, translated display names, a type, the mandatory
  flag, selection values, a visibility formula, a default (a literal fixes the value and takes the variable out of the
  questionnaire; a formula only proposes it) and the macro variable they stay linked to. A visibility formula (or a bare
  variable name) may read only earlier variables, never the element index; an unanswered controller hides its
  dependents, and hidden mandatory variables are not demanded.
* **The editor's completion is data**: after `=` the variables matching the word typed with their display names,
  after `==` and `!=` the variable's selection values in quotes; the editor itself comes with the authoring area.

## Alternatives considered

* **A dialect of the configurator's formula language.** Its grammar and value model are larger and differently
  spelled; mapping one onto the other would leak `$` and datums into library authors' rules.

## Consequences

* Rules are checked when they are edited, not first at generation: a visibility that reads later variables is refused,
  another formula with an error is shown as such (ADR-0297).
