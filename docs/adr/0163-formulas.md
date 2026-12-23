# ADR-0163: Formulas

**Status:** accepted (2026-11-23) · **Spec:** HDOC-017, HLIB-061 (T10.24); later decorations, tree item names,
T10.27 (drawing headers), T10.28 (wire symbols) · **Builds on:** ADR-0007 (page graphics), ADR-0153 (harness
library), ADR-0160 (library part windows)

## Context

Harness drawings show values that are not stored where they are drawn. Some examples:

* a symbol's text reads "Quantity: 100 pcs" from its part;
* a drawing header shows the document's name;
* a label decoration shows only when its part is in the bill of materials.

The spec's formula editor builds such a value as a chain. Each step picks a property or a converter. The last step must
have the type the place needs: text for a text, Boolean for a display condition. Clicking an earlier step drops
everything after it.

Pages already show properties through special texts (GED-009), one property per text. Those cannot prefix, convert,
look up free properties or yield Booleans, and they are tied to the project's pages.

## Decision

### A formula is a typed chain stored as data

* **The chain is a list of steps,** stored as JSON on the object that shows it (`formula` on a text, later on
  decorations and tree templates).
* **Each step has an input type and an output type** among *Text*, *Number* (a value with its unit, as properties hold
  it) and *Bool*. A step is valid only after a step whose output it takes. The first step is a source.
* **Sources:**
  * a property of an object the context offers, by key;
  * a free property (HPRT-007) of the part, by name;
  * a constant text, number or Boolean;
  * "in bill of materials" of the part, a Boolean.
* **Converters:**
  * to text (a number formatted as the display format shows values, a Boolean as yes or no);
  * prefix and suffix, text to text;
  * equals a string, any type to Boolean.
* **The scopes a source may name are the context's:** the object itself, its part, its 3D or 2D document and the
  project.
  * The opener fixes which scopes exist. A symbol in a part's 2D window has the object and the part. A nailboard text
    has all four.
  * The opener also fixes the required result type.
* **Validation:**
  * A formula is complete when its last step's output is the required type.
  * The editor offers only steps that take the current type.
  * The model rejects a chain whose types do not join.

### Evaluation

* **Evaluation walks the chain** against an environment holding the scopes' objects and the display format. A source
  whose scope is absent, or whose property is unset, gives *nothing*. Every later step then passes nothing on, and the
  formula shows nothing (or false).
* **No step has side effects,** so a formula is evaluated wherever it is drawn. Nothing is cached in the document.
* **Where a scope is missing,** the text shows the formula's description in angle brackets. The library has no document
  to read a document property from, so the symbol shows `‹Document: Name›` there and the document's name in a
  nailboard.

## Alternatives considered

* **A text expression language** (for example `"Quantity: " + part.quantity`): it would need a parser, error
  reporting and quoting rules. Users would type it where the spec builds it by picking steps. The chain is what the
  spec's UI produces, so storing the chain keeps the UI and the data one-to-one.
* **Extending special texts:** they are a single property per text, bound to pages and evaluated through page
  structure. Bending them into chains would change every page's texts.

## Consequences

* Later display conditions, tree item names and wire-symbol properties (T10.27, T10.28) add sources and contexts, not
  a new mechanism.
* A formula naming a property key that is later removed evaluates to nothing; nothing breaks.
