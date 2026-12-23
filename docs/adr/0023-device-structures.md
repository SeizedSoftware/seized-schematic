# ADR-0023: Device structures per category

**Status:** accepted (2026-11-05) · **Spec:** PRJ-026, PRJ-027, PRJ-030, PRJ-034

## Context

A project's page structure decides which identifier blocks pages use and which of them identify a page (T1.12).
Devices have had no structure of their own: a DT could hold a value in every structure block, and two functions
were the same device when their full DTs matched exactly. The spec gives each device category its own structure
scheme: general devices, terminal strips, plugs, black boxes, PLC, cables, interruption points, busbars and
mechanical devices (PRJ-026). It uses the same three states as pages (PRJ-027):

* **Identifying:** the block is part of the device's unique name.
* **Describing:** the block is stored and shown, but is not part of the unique name. `+A1-K1` and `+A2-K1` are
  the same device when the location describes.
* **Not available:** the block is not used.

Changing a category's scheme re-displays its devices under the new one (PRJ-026). Copies into a project with a
reduced structure keep their tag as displayed and adopt only the blocks the target uses (PRJ-034, ADR-0022).

Every DT computation already goes through `device_tag::Completion`: syntax, DT settings and box inheritance. That
covers displayed and full DT, adoption, the context of pages and boxes, and refresh after edits (ADR-0020,
ADR-0021).

## Decision

* **A function's category comes from its definition.** `DeviceCategory::of` maps the definition's report role
  (terminals and strip definitions, pins and plug definitions, PLC points and boxes, cables and shields, device
  boxes, busbars) and the mechanics discipline to a category; everything else is a general device.
* **Each category has a `DeviceScheme`:** the state of each structure block. The device block always identifies.
  The schemes are project settings, one per category, written like page schemes without an order. Named device
  schemes are kept in a scheme set beside the page schemes (PRJ-030). New projects use function and location
  designation, both identifying. `DeviceStructures` holds the nine schemes and lives in `Completion`, so everything
  that completes a DT sees it.
* **Not-available blocks are never part of a DT.** The DT context (`boxes::context`) offers only the blocks the
  function's scheme uses. Completing a displayed DT (`from_displayed`) leaves out blocks the scheme does not use,
  typed or inherited. Copies drop them from their stored DT (PRJ-034, replacing ADR-0022's stand-in of the page
  structure's blocks).
* **Describing blocks are not part of a device's identity.** `function::devices` groups functions by the
  identifying blocks and the device block of their category's scheme (`Function::device_key`). The full DT shown
  and reported still writes every stored block. The device navigator's structure levels are the identifying blocks.
* **Changing a scheme is a page edit of every page.** Applying a new device structure notes every component's
  displayed DT under the old structures and refreshes them under the new ones (ADR-0020's snapshot and refresh).
  Displayed DTs stay. Blocks that stop being available are dropped. Blocks that become available are completed
  from the component's context. Unplaced functions have no context, so they only drop blocks.
* **A structure change cannot be undone.** The settings are not part of the undo history, so undoing the DT
  rewrite would leave DTs the structure forbids. Like identifier updates (PDAT-012), the rewrite is permanent and
  clears the undo history.

## Consequences

* Code that compares DTs to find a device compares device keys, not full DTs.
* The product aspect and extended reference identification (PRJ-032), the superior option and the object identifier
  build on the schemes (T3.13 parts 2 and 3).
* Interruption points (Phase 4) and fluid devices (Phase 7) get their categories' schemes when their definitions
  arrive.
