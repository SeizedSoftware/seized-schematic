# ADR-0015: One drawing for every medium

**Status:** accepted (2026-11-05) · **Spec:** PAGE-041..047, PAGE-051..056, GED-054, GED-055 · **Amends:** ADR-0007

## Context
Phase 2 brings PDF export (T2.23), image export (T2.24) and printing (T2.25). Each must show a page exactly as the
editor does: formats, fill patterns, line ends, texts in their fonts and alignment boxes, docked texts, dimensions,
images, QR codes and the plot frame. Until now the editor painted straight to egui, so every output would have needed a
second copy of that drawing, and the copies would drift.

## Decision
* **A new crate, `seized-io`** (the exchange crate the roadmap names), holds what a page shows and how it is drawn:
  * `scene`: a page's content (its elements in drawing order with format, text look, dimension look, image, QR content
    and hyperlink, docking applied) and its frame view (sheet, designations, title block texts). The editor caches and
    hits, snaps and selects on it; output draws it.
  * `paint`: drawing written once against a `Surface` trait in page millimetres, y up: strokes, outlines, fills,
    dots, measured text runs, images. The surface decides units, minimum line widths, fonts and colours.
* **The editor is one surface** (`egui_surface`): millimetres to screen points, one screen point minimum width, texts
  through egui's fonts. Selection and highlight colours, insertion point markers, grips and rubber bands stay editor
  overlays outside `paint`.
* **Output media are further surfaces** in `seized-io`: PDF first (krilla), then images and printing.
* **Text is measured by the surface** that draws it, so alignment (anchors, centred dimension values) is right in each
  medium even where font metrics differ slightly.

## Alternatives
* *A display list* (shapes, fills and texts in mm, produced once, consumed by each medium): text layout needs the
  medium's own font metrics, so text would still need a callback, and the list would be a second representation to
  keep in step.
* *Rendering the editor to an image and exporting that:* no vector output, no searchable text, no links.

## Consequences
* A change to how something looks is made once and shows in the editor and every output.
* `seized-io` depends on `seized-core` and `seized-geom` only; the app supplies fonts and image files to output
  through the surfaces it builds.
