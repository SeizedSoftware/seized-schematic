# ADR-0024: Extended reference identification and the product aspect

**Status:** accepted (2026-11-05) · **Spec:** PRJ-026, PRJ-031, PRJ-032, PRJ-033, EDT-030

## Context

IEC 81346 structures a plant by three aspects. The function aspect is the function designation `=`, the location
aspect is the location designation `+`, and the product aspect is the device block `-`. PRJ-032 adds a project
switch, *extended reference identification*, that makes devices follow that standard. With it on:

* the page structure no longer structures devices;
* the device sign is always written;
* structure boxes can pass a product aspect to what lies inside them, when the product aspect is used for
  structuring.

Several effects listed in PRJ-032 depend on features that do not exist yet: the `>` marker, the superior option,
page nesting and the full DT dialog's aspect table. They come with T3.13 part 3 or with the features themselves.

The DT context (ADR-0021) already decides what completes a component's displayed DT, and `boxes::Inheritance`
holds the project's choices about what boxes pass on (PRJ-033).

Some of these settings change what completes DTs: the device schemes (ADR-0023), the nesting options and the two
switches here. Until now, changing them left existing DTs computed the old way. EDT-030 says such a change forces
re-editing every affected component.

## Decision

* **Two project settings, kept in `Inheritance`.**
  * `project.structure.extended_reference` (shown on the Structure tab): with it on, the page offers devices no
    structure identifiers. Only structure boxes and device boxes give context. The displayed DT always carries the
    device sign, whatever the DT settings say.
  * `project.structure.product_aspect` (shown on the Display tab, effective only with extended reference
    identification): structure boxes carry a product aspect, a value of their device block. Structure boxes
    containing a component then give its context a device prefix, their product aspects joined from the outside
    in. That is the same prefix device boxes give (ADR-0021), so `-Q1` inside a structure box `-K01` is
    `-K01-Q1`. A device box inside such a structure box already holds the product aspect in its own DT and passes
    its full device identifier on.
* **Changing what completes DTs re-derives them.** When a setting changes the completion's device structures or
  inheritance, `AppState::set_setting` re-derives every DT with `device_structure::restructure` (ADR-0023). It does
  so permanently, keeping what components show. Upper-case conversion applies to new input only (DEV-059), so the
  re-derivation never converts case.

## Consequences

* Toggling structure-box nesting (EDT-030) now re-edits the components in structure boxes as the spec asks.
* A project switched to extended reference identification needs structure boxes around pages that should keep
  structuring their devices, as PRJ-032 recommends.
