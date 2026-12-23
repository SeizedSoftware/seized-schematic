# ADR-0076: Plot frames as files

**Status:** accepted (2026-11-14) · **Spec:** MD-046, MD-047, PRJ-007, PAGE-024 · **Supersedes in part:** ADR-0014
(built-in plot frames) · **Builds on:** ADR-0066 (forms), ADR-0075 (form editor)

## Context

ADR-0014 built the plot frames in: two frames as static data, looked up by name from the page alone
(`plot_frame::of(page)`). MD-046 makes plot frames master data, edited in their own editor (T5.17) and stored as
files. MD-025 says a project uses its own copies of master data. A page therefore needs the frame its project holds,
which a lookup from the page object alone cannot find.

## Decision

* **A plot frame is a typed value** (`PlotFrame`), serialised as TOML: one `<name>.sschframe` file per frame in
  the plot frames folder (`user.plot_frames_dir`), as forms are (ADR-0066).
* **Projects keep copies.** A frame a project uses is a `plot_frame` object under the project root holding its
  TOML. The pool's file is copied into the project when a page or the standard plot frame first names it (Page
  properties, New page).
  * Later edits of the file reach the project only through master data synchronization (T5.33), as MD-025
    requires.
* **Lookups take the document:** `plot_frame::of(doc, page)` and `named(doc, name)`. The order is:
  1. the project's copy;
  2. the built-in frame of that name;
  3. the default.

  Every caller (sheet size, column and row at a point, path designations, DT adoption, path texts) passes the
  document. Parsed frames are cached per text, so drawing parses each copy once.
* **The delivered frames stay built in** ("A3 landscape", "A4 portrait"). Pages of older projects and of projects
  without copies keep working. `install_delivered` writes them into the plot frames folder when it lacks them, so
  they can be edited and copied there.

* **The editor** (MD-046) opens frame files as pages of a frame-editing project, as the form editor does
  (ADR-0075, `editing_project.rs`).
  * Title-block lines are line elements; rectangles and straight polylines are kept as their sides. Captions are
    plain texts. Property fields (page or project property, full page name, sheet) are `frame_field` elements.
  * The rest of the frame (size, columns, rows, reporting direction...) is a property of the page.
  * The page shows an editing copy of the frame without its title block, named `~edit:<name>`. The sheet, border
    and path designations are therefore drawn, and change as soon as the properties change, while the title block
    is edited as elements. Editing copies are never offered as frames.
  * Closing saves every open frame to the folder. Curves, images and other elements a frame cannot keep are
    listed by count.

* **Column and row texts (MD-037)** are a frame's optional list of designation positions. Without one, the
  designations stand centred in each path along the border. The editor shows each as an element, and "place
  again" puts one per path at the edges. Every renderer reads the positions from `FrameView`.
* **Inverse numbering (MD-034)** reverses an axis's designations. "Only from boxes" (DEV-033) on a frame makes every
  page with it adopt DTs only from boxes.
* **CAD blocks (PAGE-039):** the frame can be written as one block of its name. A report page's form graphics,
  marked when generated, can be written as one block of the form's name.

## Alternatives considered

* **A frame registry filled when a project opens:** with several projects open, two copies of one name would collide.
  Rejected.
* **The frame's definition stored on every page:** each page would hold a copy of the same text, and changing the
  frame would rewrite every page. Rejected.

## Consequences

* Title blocks hold lines and texts only. Curves and images in plot frames would need a general graphics list on the
  frame and in every renderer (screen, PDF, DXF). They are reported, not kept.
