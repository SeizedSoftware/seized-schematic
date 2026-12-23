# ADR-0160: Library part windows

* Status: accepted
* Date: 2026-11-23
* Task: T10.19 (spec HLIB-040, HLIB-041, HLIB-042, HLIB-045, HLIB-056); later T10.20 … T10.24 (HLIB-043 …
  HLIB-064, HPRT-040, HPRT-042, HDOC-017)
* Builds on: ADR-0007 (page graphics), ADR-0118 (3D viewport), ADR-0119 (rigid transforms), ADR-0120 (part models
  from STEP), ADR-0124 (model views, hidden-line projection), ADR-0154 (pins), ADR-0156 (placements in 3D documents)

## Context

A library part carries its own geometry: a 3D window, in which the part is modelled from simple solids or imported
from a CAD file and its pins, handles, mounting points and leading paths are placed; and 2D windows, symbol drawings
that stand for the part in nailboards and cable drawings. Placed parts show this geometry in 3D documents, and their
pins and mounting points are where wires attach and other parts snap to.

Until now a placed part is drawn as a box (ADR-0156), and pins and mounting points are positions typed into lists.

## Decision

### The 3D window is a stored scene

* A part's 3D window is a tree of objects under the part in the library: **primitives** (cuboid, cone, cylinder,
  tube, torus, sphere, extrusion of a profile, revolution of a profile) with their parameters, **imported meshes**
  (ADR-0120's tessellated bodies), **pins** (ADR-0154's pins get a position and an orientation in the window),
  **handles** (the main handle is the placement origin), **mounting points**, **leading paths**, **auxiliary objects**
  (planes, grids, coordinate systems, annotations), and **groups**. Each has a rigid transform (ADR-0119), a uniform
  scale, a name, the flags selectable, highlightable and visible, and a colour.
* Primitives stay parametric: the window stores the parameters (a tube's inner and outer radius), never the
  triangles. `seized-geom` tessellates them on demand; a mesh is the window's output, not its content.
* The window is shown in the existing 3D viewport (ADR-0118): its navigation cube, rotation arrows, home view, fit,
  zoom, the numeric keypad's standard views and the render modes solid, solid with wires and wire.
* **Selection** picks by the ray against each object's tessellation: click, Ctrl, rectangle, and the Alt+click list;
  an object whose selectable flag is cleared is never picked. Move and Rotate change the transform in global or
  local coordinates; Scale is uniform.
* **Measuring** is temporary: chains of points (free, key points of the tessellation, or on a surface) with each
  link's length and the total; nothing is stored.

### Placing uses the window

* A placed part (ADR-0156) is drawn as its window's meshes transformed by the placement; a part without a window
  keeps the box. Its pins, mounting points and handles are the window's logic objects transformed the same way, so
  wires attach to real pin positions and parts snap to real mounting points.

### 2D windows

* A 2D window is a symbol drawing in the page-graphics model (ADR-0007) stored under the part, with the connecting
  point, end points and clip points as fixed logic objects. A 2D window derived from the 3D window projects the pins
  along Z; a symbol derived from the 3D model uses the hidden-line projection of model views (ADR-0124).

## Alternatives considered

* **Storing triangles**: every parameter edit would rewrite meshes, and the properties panel could no longer show a
  tube's radii; parameters are small and tessellation is cheap.
* **A separate geometry file per part**: it would travel separately from the library's export file (ADR-0157 …
  T10.16) and its multi-user locks; objects under the part travel and lock with the part.

## Consequences

* Export and import of parts (T10.16) carry the windows unchanged: they are objects under the part.
* Every later window feature (primitives by mouse, alignment, patterns, leading paths, 2D drawing) adds object kinds
  or edits, not storage.
