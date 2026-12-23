# ADR-0102: PDF device pages and the device tree

**Status:** accepted (2026-11-18) · **Spec:** PAGE-044, PAGE-048, PAGE-049, PAGE-050, PAGE-043 *(rest)*
(T6.38) · **Builds on:** ADR-0014 (plot frames), the PDF writer of T2.23

## Context

A PDF export can carry a device tree in its bookmarks and a generated data page per device
(PAGE-044). The tree mirrors the device navigator: structure, device, representation type and
then function. A function's node shows its placement. A device's node, and its representation
type nodes, open the device's page.

A device page has a header with the full DT and three areas: device properties, part
properties and references. The PDF scheme decides:

* whether device pages are made;
* which devices get one, through a filter on the main function's properties;
* the order of the areas, and which are on;
* whether references to function placements and to report entries are listed;
* the properties each area prints, with their multilingual names (PAGE-048, PAGE-049).

Jumps connect the pages. The DT in a device page header leads to the main function. The middle
of a main function on a schematic leads to its device page. References lead to what they name.

What exists:

* `pdf::export` writes `output::Page`s. Each holds a `PageContent` of scene items, a frame and
  jumps to other pages by page id. Its outline is built from one bookmark path per page.
* `function::devices` and `device_tree::tree` give the devices and the navigator's tree.
  `derived::value` reads any property as shown.
* The project keeps copies of the parts its functions reference, and
  `part_structure::components` gives an assembly's or module's positions.

## Decision

* **Device pages are synthetic output pages, never project pages.** They are built at export
  time and never stored, so the project does not change and nothing has to keep them up to
  date.
  * `seized_core::device_pages` turns a device into a `DevicePage`: its DT and its areas, each a
    list of rows (name, value, and optionally a target object). It also builds the tree as
    bookmark paths with targets.
  * `seized_io::device_page` lays a `DevicePage` out as text items on a frameless A4 portrait
    sheet. It continues on further sheets when the rows do not fit, and returns each row's link
    area.
  * The app gives each device page a fresh `ObjectId` and appends the pages after the exported
    project pages. Jumps reach them by that id like any other page.
* **The outline takes extra entries.** `pdf::Options::tree` holds bookmark paths. Each one has
  a target page and a point on it, and is added after the pages' own bookmarks. A node points
  where the first entry that created it points. The tree's entries are ordered device, then
  representation type, then function, so the inner nodes reach the device page when there is
  one. Without device pages they reach the first placement.
* **Configuration lives in the PDF scheme** as one TOML value, `device_pages`, beside the
  existing values. This avoids a second scheme group for one export.
* **Output languages (PAGE-050).** The project setting `project.pdf.languages` is the
  alternative list, chosen from the project's translation languages. A scheme's own list
  overrides it. An empty list falls back to the display languages, as before. The first
  language names the device page texts.

## Consequences

* Device pages cost nothing when they are off, and they cannot go stale.
* Read-only and "quick web display" (linearised) PDFs are not produced. The PDF library writes
  neither encryption with permissions nor linearisation hint streams. Post-processing would
  mean rewriting every string and stream of the file. Both are recorded in KNOWN-GAPS rather
  than offered as options that do nothing.
* The red jump frame is JavaScript. As before, PDF/A suppresses it.
