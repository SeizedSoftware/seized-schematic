# ADR-0017: DXF and DWG exchange

**Status:** accepted (2026-11-05) · **Spec:** PAGE-027..040, PDAT-022

## Context
Pages are exchanged with other CAD systems as DXF and DWG (PAGE-027): geometry only, layers, colours, fonts and line
types mapped by a scheme (PAGE-032..038), files named and foldered per scheme (PAGE-033), and imported as graphics
pages or into a page (PAGE-029..031, PAGE-034). DXF is an open, text-based format with mature Rust support (the `dxf`
crate reads and writes R12 to R2018). DWG is closed: no maintained Rust library reads or writes it.

## Decision
* **DXF through the `dxf` crate**, in `seized-io::dxf`. Export works from the page scene (ADR-0015) rather than a
  drawing surface, so CAD gets real entities: lines, light-weight polylines with arc bulges (rectangles, polygons,
  sectors), circles, arcs, ellipses, flattened splines, texts with their height, angle, justification and mapped
  style, images as IMAGE entities, solid fills as SOLID triangles, fill patterns, QR codes and dimensions as lines,
  solids and texts. Every entity carries its mapped layer, colour (ACI), line type (a LTYPE built from the internal
  pattern, scaled by the element's pattern length) and line weight. Units are millimetres.
* **Mapping lives in a DXF/DWG scheme** with the tables of PAGE-035..038 (layers, colours, fonts with scale, line
  types); unmapped items convert by default (layer names as they are, the nearest ACI colour, a standard line type
  name).
* **DWG through an external converter** the user installs (the ODA File Converter), named in a setting: DWG export
  writes DXF and converts it; DWG import converts to DXF first. Without the converter, DWG is refused with a message
  saying so.
* **Import** turns DXF entities into graphical elements and texts on graphics pages or an open page, mapping layer
  names back (standard layers recognised, unknown ones created, PDAT-022).

## Alternatives
* *Writing DXF by hand:* simple for lines, but tables, handles, versions and reading would be a second DXF library.
* *A DWG library through FFI (LibreDWG, GPL; ODA SDK, licensed):* licensing and build burden across platforms.

## Consequences
* DWG needs the converter on the machine; the setting's absence is the only failure mode, and it is reported.
* Blocks for symbols, forms and plot frames (PAGE-039, PAGE-040) come with those objects (Phases 3 and 5). Symbols
  as blocks arrived with ADR-0035, which also repairs defects of the `dxf` crate's output.
