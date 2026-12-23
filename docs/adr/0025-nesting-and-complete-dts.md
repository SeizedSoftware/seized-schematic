# ADR-0025: Nesting structure identifiers and complete DTs

**Status:** accepted (2026-11-05) · **Spec:** PRJ-033, PRJ-032, EDT-030

## Context

A displayed DT is completed by its context (ADR-0021): typed blocks replace the context's, missing blocks come from
it. PRJ-033 adds two ways of nesting instead of replacing:

* **Page nesting.** The page's structure identifiers are combined with the component's. A motor `=DD+EE-M1` on
  page `=AB+OC/3` has the full DT `=AB.DD+OC.EE-M1`; without page nesting it is `=DD+EE-M1`.
* **Always nest structure identifiers at components.** The identifiers of the boxes around a component are
  combined with the component's: `=.A2-F1` in an environment `=A.A1` becomes `=A.A1.A2-F1`.

A DT prefixed with `>` is complete and stops nesting (PRJ-033). It also stops completion, because it names
everything that belongs to it.

Refreshes keep displayed DTs (ADR-0020, ADR-0021, ADR-0023) by turning a full DT into its displayed form and back
in a new context. So `from_displayed(displayed(dt, ctx), ctx) == dt` must hold. Without a way to say "complete", it
already failed in two cases:

* a component with no value in a block its page fills;
* a device identifier that does not start with the prefix of the device box around it.

## Decision

* **The context says which blocks nest.** `Context::nests` lists them. A value from the page nests with page nesting
  on. A value from boxes (structure boxes, or the device box around) nests with "always nest" on. Both are
  settings in `boxes::Inheritance`. Page nesting does nothing under extended reference identification, where the
  page gives devices no structure (ADR-0024).
* **Typed values in a nesting block are appended.** `from_displayed` joins the context's value, the block's
  separator and the typed value with its leading separators trimmed. So `=.A2` and `=A2` both give `=A.A1.A2`.
* **`>` before a DT makes it complete.** The typed blocks are the DT. Missing blocks stay empty, and the device
  identifier does not nest under device boxes.
* **`displayed` writes the shortest form that reads back the same.** It writes:
  * blocks equal to the context's: left out;
  * nested values: the part after the context's;
  * the device identifier: without its device box prefix.

  When no such form exists, it writes `>` and the full DT: a block empty where the context has a value, a nested
  value outside the context's, or a device identifier outside its box's prefix.
* `>` is per DT, not per block. PRJ-032's per-block `>` under extended reference identification needs a notation
  for marking single blocks. It comes with the product aspect's full DT table, if at all.

## Consequences

* Components moved out of a box with Shift keep their full DT (EDT-030). Their displayed DT then shows `>` where
  the full DT can no longer be expressed relative to the new context.
* Every DT round-trips through its displayed form, so refreshes never change a DT they should keep.
