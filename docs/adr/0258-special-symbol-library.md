# ADR-0258: Special symbols as a library, and signs of sequence sheets

**Status:** accepted (2026-12-23) · **Spec:** GED-087, GED-089, GED-090 (T14.15) · **Builds on:** ADR-0116 (operational
sequence sheets), ADR-0086 (macros) · **Replaces in ADR-0116:** the special symbol as a type in a setting

## Context

ADR-0116 chose a table in the program over a library of symbols without graphics, because the forms needed only three
arrangements. With forms of the user's own that no longer holds: another column width needs another arrangement of the
texts, and the program offered none.

## Decision

**The special symbols are symbols.** The delivered library `Functional_Symbol` has three without graphics: 1 text-based,
2 symbol-based, 3 GRAFCET variable table. Their property placeholders say which texts functional placing places, and
where. Variants A and B place every text, C the device tag, D the variable. The library is built by the program like the
other starter libraries, and cannot be placed as components.

**The project settings name a symbol**: library, number and variant. A project can name a library of its own, drawn in the
symbol editor. A symbol or variant that is not there is an error with its name, not a silent default. The old settings
`special_symbol` and `special_variant` are gone; a project that had set them gets the default, symbol 1.

**The graphic** comes from the function's symbol, or from a macro with "Place functional with macro graphic". A macro's
content becomes plain graphics (`macro_graphic`): its shapes and its symbols' shapes, without functions or connections. It
is reduced to the target size like a symbol. A function without a symbol asks for one in the symbol selection. While it
hangs on the cursor, Tab steps through the variants, and Shift+Tab through the macro's representation types.

**Signs.** Arrow, signal point, AND and OR are graphics with commands of their own, not symbols: they carry no function and
must not take part in connection logic.

## Consequences

* A special symbol of the user's own is made, stored and exchanged as any symbol.
* The symbol-based report for functional diagrams draws each device's symbol, reduced to its cell as functional placing
  does. The text-based one only fills texts.
