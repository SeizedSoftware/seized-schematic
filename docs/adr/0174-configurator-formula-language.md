# ADR-0174: Configurator formula language

**Status:** accepted (2026-11-24) · **Spec:** ECC-005, ECC-006, ECF-003, ECF-004, ECF-005, ECF-007 (T11.3), the
formula requirements ECF-006…ECF-053 built on it later · **Builds on:** ADR-0173 (component model)

## Context

Almost all configurator behaviour comes from a small expression language (spec e4). Parameter values and disablers
whose text starts with `=` are formulas.

* **What formulas read.** A formula reads the component it is evaluated on (`this`), its parameters (`$Name`) and its
  parent (`mc.`).
* **What formulas can do.** Formulas call methods by name, with the parentheses optional when there are no
  arguments. They use the spec's operators and precedence, nested comments and apostrophe-delimited text with
  backslash escapes.
* **Failures.** A failing formula must never stop the calculation of a project. The parameter shows an error text
  and the message goes to the log. A circular dependency is reported on every parameter of the cycle (ECF-007).

## Decision

* **A hand-written lexer and recursive-descent parser produce a syntax tree.**
  * The grammar follows the spec's precedence, highest first:
    1. unary minus and `not`;
    2. `*`, `/`;
    3. `+`, `-`;
    4. comparisons;
    5. `and`, `or`, `implies`;
    6. the conditional `c ? a : b`.
  * Postfix method calls and `.$Name` member access bind tighter than unary minus, so `-2.3.floor()` is `-(2.3.floor())`
    and `(-2.3).floor()` is `-3`, as ECF-003 says.
  * `if c then a else b` is a primary.
  * Block comments nest. Text literals take `\'`, `\\`, `\n`, `\t`, `\r` and `\f`.
  * Numbers use the decimal point whatever the display language.
  * A parser generator would bring a dependency and a grammar file for a language this small. Hand-written, the
    parser's error messages can name the position and what was expected.
* **Values are the component model's datum (ADR-0173).** Booleans are three-valued: null is *unknown*, and `and`,
  `or` and `implies` follow Kleene's rules.
  * Integers are 32-bit. An overflow is an error, not a wrap.
  * Integer division truncates, as the spec's Java origin does, and division by zero is an error.
  * Mixing an integer and a real gives a real.
  * The later collection types (Set, Bag, the maps, Pair) and their result rendering (ECF-006) extend the datum in
    their own tasks; nothing here assumes the datum's variants are closed.
* **Evaluation is on demand, with a visiting set.**
  * A parameter's value is the instance's own value. A value whose text starts with `=` is a formula. Otherwise the
    formula of the most derived class that defines the parameter is evaluated (ADR-0173).
  * Each evaluation carries the chain of (component, parameter) pairs it is evaluating. Reaching a pair already on
    the chain is a recursion error naming the chain (`B.Result -> B.B -> B.Result`).
  * So every parameter of a cycle reports the error when it is evaluated, and parameters outside the cycle do not.
  * There is no cache yet. The formula cache of ECF-053 is an explicit switch added with it, so a wrong cache can
    never hide a change.
* **Errors are values of the evaluation, not panics.** An evaluation returns its value or an error text.
  * A dependent formula fails with the error of the parameter it read.
  * The caller decides what to show: the project tree shows the text in place of the value, and generation logs it.
* **Disablers are formulas on nested components.** An installed component's disabler is defined in the library and
  copied to each instance made from it. It can also be set on the instance.
  * It is evaluated only in projects, with `this` the instance and `mc` its parent.
  * A disabled component, and everything below it, is left out of the project's structure.
  * A disabler that fails counts as enabled, and its error is reported. The maximum principle keeps a component
    whose switch is broken visible, rather than silently dropping it.
* **The method library starts with what the core acceptance criteria use.**
  * On numbers: `floor`, `ceil`, `round` and `abs`.
  * On text: `size`, `toUpperCase`, `toLowerCase` and `contains`.
  * On components: `name` and `$Name`.
  * Each method is looked up by name and argument count, so overloads (ECF-003) are separate entries. The full
    library comes with T11.20 onward.

## Alternatives considered

* **Rhai, the script language (ADR-0093), as the formula language.** The spec fixes the formula syntax (`$Name`,
  `mc.`, apostrophe strings, `=` and `<>` as comparisons, `implies`). Rhai's syntax differs from it on each of these.
* **Evaluating eagerly over the whole project after each change.** It is simpler to keep consistent. But every edit
  would recompute every formula, and one bad formula would surface everywhere at once instead of on the parameter
  that is wrong.
