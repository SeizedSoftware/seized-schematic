# ADR-0147: The web project viewer

* Status: accepted
* Date: 2026-11-23
* Task: T9.14, T9.15 (spec CLD-070 … CLD-077, CLD-078 …)
* Builds on: ADR-0015 (drawing a page once for every medium), ADR-0143 (glTF), ADR-0146, ADR-0148

## Context

The web viewer shows a published project in the browser:

* its pages and its 3D layout;
* search over the pages;
* line width and colour modes;
* keyboard shortcuts;
* versions;
* sharing with the data-management rules;
* an offline cache;
* red-lining and green-lining markups (T9.15).

Reviewers use it without installing anything. The desktop client authors and publishes.

The phase plan proposed compiling the editor's drawing code to `wasm32-unknown-unknown` and reading a display-list form
in the browser. Weighed against what exists, that is the wrong cost:

* Every output medium already draws a page through one function and one trait (`output::draw_page`,
  `paint::Surface`, ADR-0015). A new surface reproduces exactly what the editor draws.
* SVG is a surface the browser renders natively. Its texts stay text, so search, selection and accessibility come
  free. "Uniform line width" and the colour modes become CSS on the drawing, without drawing again.
* A wasm viewer would bring a second build target, a JavaScript bridge and the font machinery to the browser. The
  spec accepts that fonts and line widths differ between browser and client (CLD-070).

## Decision

### The published form

* `seized_io::svg` is a `paint::Surface` writing SVG:
  * lines and outlines are SVG strokes carrying their width;
  * fills are paths;
  * texts are `<text>` elements, positioned and turned as `paint` measures them;
  * images are left out;
  * the strokes carry a class, so the viewer's "uniform width" overrides them.
* The **viewer form** of a project version is one JSON document (`seized_core::viewer::Form`):
  * its pages in order, each with its name, its SVG and its texts;
  * its 3D layout as the glTF of ADR-0143, when it has one.
* The **desktop** writes the form when publishing, from the open project, with the same page contents the PDF export
  draws. The server never renders. It stores and serves.
* Publishing also uploads the project's archive into data management (CLD-074). The archive and the view are the same
  project there.

### The server

* **Projects** and their numbered **versions**:
  * A viewer project belongs to the data-management project item it was published with. It is seen and shared exactly
    as that item: same grants, same `cloud_access` checks (CLD-071, CLD-075).
  * Each version is a form blob (ADR-0148).
  * Adding a version keeps the older ones, listed newest first (CLD-074).
  * Deleting the latest version makes the one before it current (CLD-076). Deleting a project removes its versions
    and their markups; the archive stays in data management.
* **Search** (CLD-072): case-insensitive substring search over the current version's page texts, by
  `seized_core::viewer::search`. Pages only.
* **License tiers** (CLD-070): an organization is in the free tier or the demo tier. The operator sets it. In the demo
  tier, adding projects is refused.
* **The viewer application** (`/viewer/`): static HTML, CSS and JavaScript compiled into the server binary, served
  without a token. It works with the member's token, kept in the browser.
  * It lists the projects and shows a version's pages from their SVG.
  * It searches through the server and switches line width and colour mode by CSS.
  * Its keyboard shortcuts come from `seized_core::viewer::SHORTCUTS`, served as JSON, so the shortcut table is one
    tested list (CLD-073).
  * It caches a project for offline viewing in the browser's cache storage (CLD-077).

### What waits for T9.15

* Markups, the 3D area and its gestures.
* Markups are stored per version, so deleting a version takes its own and keeps the others (CLD-076).

## Consequences

* Pages look in the browser as the SVG renderer draws them: the same geometry, the browser's fonts.
* No WebAssembly build; the browser code is a few hundred lines with no dependencies.
* The desktop can publish only the project it has open. A project published from data management without the desktop
  has its archive but no view until someone publishes it from the client.

## Amendment (2026-12-24, T14.30)

The viewer is signed in to with the account and shares its frame with the server's other pages
([ADR-0303](0303-pages-in-the-browser.md)). Its scripts are files, so that nothing in a published drawing runs. Offline,
it shows the projects kept in this browser; before, a missing connection was answered with the page itself.

## Amendment (2026-12-24, T14.31)

* **Publishing from the browser**: the server has the project drawn by the command line program
  ([ADR-0304](0304-the-server-runs-the-program.md)). A version can also be added, shared and deleted at the viewer
  itself. Everybody the project is shared with gets a mail about a new version.
* **The form has the devices** with the areas they take on the pages. The viewer lists them, frames the chosen one and
  names the pages it is on, and a click on a device in the drawing chooses it.
* **The form has the project's other languages**: for each, the pages that differ from the published ones. The search
  goes through the pages in the chosen language. An older form has neither, and is shown as before.
* **The desktop shows the viewer in a window** (`seized-webview`), without drawing tools and offline copies, which are
  the browser's (CLD-070). Where the system has no web view, the window has a link.
* **Demo tier**: an organization gets its sample project by publishing it before the operator sets the tier. Sharing with
  teams is in every tier, because no function depends on a licence (SYS-017).
