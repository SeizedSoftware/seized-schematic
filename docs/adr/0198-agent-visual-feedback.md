# ADR-0198: Visual feedback for agents

**Status:** accepted (2026-12-02) · **Spec:** MCP-006 (T13.8) · **Builds on:** ADR-0015 (raster export through the
shared paint code), ADR-0194, ADR-0196 (highlighting agents' changes) ·
**Amended by:** ADR-0300 (exact boxes, more kinds numbered, 3D views and form pages, zoom)

## Context

An agent that edits a drawing should see it: whether a symbol landed where it meant, whether texts overlap. It must
also be able to name what it sees, so a picture needs a key from what is drawn to the objects behind it; and it should
be able to show the user what it means.

## Decision

* **`page.render`** draws a page with the raster renderer the image export uses (`seized_io::raster`, the PDF's paint
  code), at a width the agent asks for (100 to 4000 pixels), and answers MCP image content (`image/png`) beside
  structured content. With a `region` in page millimetres the page is drawn wide enough for the region to get those
  pixels (refused beyond 12 000 pixels for the whole page) and cut out.
* **Identifiers are boxed and numbered on the image** (on by default): each device (function) on the page gets a
  two-pixel box around the group of items drawn around its symbol, joined by gaps under 5 mm, so the contact image a
  device draws at the foot of its path stays out of the box, and a number above it, numbered top to bottom, left to
  right. The digits are a 3 × 5 bitmap scaled twice, drawn without fonts. The structured content maps every number to
  the device's id, device tag, and box in image pixels and page millimetres, with the scale and the page millimetres
  of the image's top left corner, so an agent can go from what it sees to an id and to coordinates.
* **`objects.move`** moves elements by millimetres as Move does in the editor (`transform_elements`), with dry runs.
* **`view.show`** opens a page in the user's editor and highlights objects there for the three seconds agents'
  changes are highlighted (ADR-0196).
* **Deterministic.** The renderer is the export's, the fonts the bundled ones; a golden image of a page's drawing area
  (`crates/seized-schematic/tests/golden/mcp-page.png`, blessed with `SEIZED_BLESS=1`) is compared pixel for pixel.
  The title block is left out of it: it shows when the page was changed.

## Alternatives considered

* **SVG instead of PNG.** Exact, but agents' vision reads raster images; the export renderer already produces them.
* **Labels with the device tags drawn on the image.** Longer, overlapping each other and the drawing's own tags;
  numbers with a key stay small and unambiguous.

## Consequences

* Agents get images without a window: the headless instance renders the same pixels.
