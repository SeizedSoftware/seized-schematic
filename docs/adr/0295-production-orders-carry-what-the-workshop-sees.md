# ADR-0295: A production order carries everything the workshop looks at

**Status:** accepted (2026-12-24) · **Spec:** BLD-028, BLD-029, BLD-035…039, BLD-042, BLD-048, MFG-020 (T14.28) ·
**Amends:** ADR-0213

## Context

An order's 3D view drew boxes, without wires, drill holes or the parts' own models, and nobody could look up the
schematic page of an item. A workshop computer has neither the project nor its parts database, and should not need them.
Label printers and wire machines were stored as addresses that nothing was ever sent to.

## Decision

* **The order holds the geometry, the server the heavy files.** Wire routes, connection points, drill holes and, for a
  part with a 3D model, the model's hash and position are part of the order. The models themselves, and a picture of every
  schematic page an item is drawn on, are files of the organization on the server, named by the hash of their content.
  The desktop asks which of them the server lacks and sends only those, so a series or a second order of the same
  parts sends nothing twice.
* **Files go when no order names them any more**, at the administrator's clean-up and not before a day has passed,
  because an order may still be on its way.
* **Models are fetched beside the work.** Until one has arrived its box stands for it, so a slow network delays the
  looks and not the work. A workshop computer keeps models for 90 days after their last use.
* **Pictures of pages are PNG, 2400 pixels wide.** The viewer's SVG has its texts as text, which the program's SVG
  renderer cannot draw without fonts of its own. An order read from a project backup has no pictures: the server and a
  backup on disk are read without the drawing code.
* **A backup on the user's computer is read there.** Only the order's data and models go to the server, so the size of
  the project does not matter.
* **Labels and wires go to a device's address:** a folder, which the vendors' programs watch, or `host:port`
  for a raw TCP connection. A workshop without a label printer gets labels drawn as PDF for any printer of the system.
* **The production package (MFG-020) is one ZIP archive**: `package.json` with the layout spaces and pages,
  `connections.json`, and per layout space its placements as AutomationML and its 3D graphics. Nobody publishes a
  format for such an application, so the archive uses open ones and names its version.

## Alternatives considered

* **Give the workshop the project.** It would need the desktop's rights, locks and parts database, and everybody at a
  bench could read all of it.
* **Embed the models in the order.** Every change of a state would rewrite megabytes.

## Consequences

* Creating an order of a large project takes longer: each page is drawn once, and the first order sends all models.
* Project backups and copies now contain the 3D models. They left them out, so a restored project showed no models and an
  order from a backup had only boxes.
