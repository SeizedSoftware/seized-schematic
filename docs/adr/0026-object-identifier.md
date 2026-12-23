# ADR-0026: The object identifier of pages

**Status:** accepted (2026-11-05) · **Spec:** PRJ-029, EN 61355

## Context

EN 61355 identifies a document by the object it documents. PRJ-029 lets a page structure use an *object identifier*
before the document type: `-K01.Q01&EFS/1` is page 1 of document type EFS about the product `-K01.Q01`. The object
identifier is either the identifier of one block (function `=`, location `+` or product aspect `-`, which is
syntax-checked) or free text such as a type number (not checked; recognised by having no sign, or several). It
identifies pages, so `-K01.Q01&EFS/1` and `-K01.Q02&EFS/1` are different pages. It needs extended reference
identification (ADR-0024). It combines only with the document type, in that fixed order. Renaming an identifier
in structure identifier management renames it in object identifiers too.

Pages hold their structure as one property per identifier block (T1.11), and everything about page names works on
blocks: page schemes and their states, full names, parsing, dialogs, the page tree, copying between structures and
sorting.

## Decision

* **The object identifier is a page block,** `Block::ObjectIdentifier`, the first of `PAGE_BLOCKS`. It has no sign
  of its own: its value carries one (`-K01.Q01`) or none (free text). Formatting writes the value as it is.
  Parsing a full page name takes it as the text up to the next allowed block's sign or the page separator.
  Validation checks a value with exactly one leading block sign as that block's identifier. Anything else is free
  text that may not hold `/`. It has no identifier table and sorts naturally.
* **The page scheme switches it on.** A scheme with the object identifier identifying uses it for structuring. The
  Structure tab sets that with a checkbox, offered only with extended reference identification. Ticking it makes
  every other block not available except the document type, and orders the object identifier first. Without
  extended reference identification, a stored scheme's object identifier counts as not available.
* **Identifier renames reach it.** Renaming a block's identifier rewrites the object identifiers that are that
  block's sign followed by the old identifier, or one of its sub-identifiers.
* A sample page scheme, "Object identifier and document type", is shipped.

## Consequences

* Page dialogs, the page tree, copying pages and page uniqueness checks take the object identifier as one more
  block, with no code of their own.
* PRJ-029's option to show sub-structures as separate tree nodes ("detached representation") is a page tree setting
  and is not part of this ADR.
