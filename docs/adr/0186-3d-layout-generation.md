# ADR-0186: 3D layout generation

**Status:** accepted (2026-11-30) · **Spec:** ECM-052 to ECM-055, ECM-014, ECA-047, ECT-029 (T11.39); enclosures
and surfaces follow in T11.40, devices, rails, ducts and busbars in T11.41 · **Builds on:** ADR-0106 (panel
layout), ADR-0119 (the 3D scene model), ADR-0128 (device logic: handles and mounting points), ADR-0131 (3D macros),
ADR-0175 (schematic generation), ADR-0192 (the derived discipline structure)

## Context

A configured machine knows its cabinet: the enclosure, the panels in it, the rails and ducts on them and the
devices on the rails. The 3D module turns those discipline components into a 3D mounting layout in the generated
schematic project, with the same plug/socket mechanism the schematic and text disciplines use, and places each
object relative to an object placed before it through named mounting points ("mates").

## Decision

* **The Layout3d system library** supplies the component classes: `LayoutSpace`, `Enclosure`, `EnclosurePart`,
  `Plane`, `MountingPanel`, `FreeMountingPanel`, `Area`, `Cutout`, `WireDuct`, `MountingRail`, `BusBarSystem` and
  `Device`, beside `LayoutDiscipline` and `LayoutMacro`. A component's 3D class is the first of these its class
  derives from (`config_layout3d::class_of`).
* **A class deriving a 3D component type directly is a level** (ECC-008), as one deriving the mechatronic
  component is, so the permitted levels keep the 3D chain in order when components are inserted.
* **The 3D structure is derived** (ADR-0192), from the enabled components with a 3D class below a project's root:
  a component whose `Plug` value equals another's `Socket` value goes below that one (the nearest in the
  configuration when several have it; a component may have several sockets, as an enclosure that is mounted on
  and also continues a chain), else below its nearest 3D ancestor in the configuration, else it is a root.
  Siblings are ordered by their `Position` parameter (whole numbers numerically, before texts, texts in natural
  order), then in the configuration's order. Plugs and sockets are `Plug` and `Socket` typed parameters, else
  parameters named so.
* **The 3D parameter types** are named types over the basic ones, accepted wherever a type is: `Dimension`,
  `Coordinate`, `Mate` and `Grid` are lists; `DimensionMap`, `CoordinateMap`, `MateMap`, `PropertyMap`,
  `SupplementaryMap` are maps; `IndexedPropertyMap` is a list (from index 1) or a map by index; `PartNumber`,
  `ArticleVariant`, `DrillingPatternVariant`, `DeviceTag`, `Id`, `BusBarId`, `MateMarker` and `Macro3D` are text.
  Readers turn a value into what placement uses, by the component's 3D class:
  * a dimension (`Dimension`/`DimensionMap`): height, width, depth for enclosures, their parts, panels and planes;
    height, width, angle for areas; length, angle for rails, ducts and busbars; angle for cut-outs and devices;
  * a coordinate (`Coordinate`/`CoordinateMap`): x, y;
  * a mate (`MateMap`, or a `Mate` list in the spec's positional orders): source and destination handle, the
    destination optionally qualified `<object, plane or marker>:<handle>`, offsets dx, dy, dz, one angle or three,
    and whether the offsets are in the destination's coordinate system;
  * an indexed property map: refused on the classes the spec does not allow it on, and a list's entries are
    indices 1, 2, … (empty entries explicit).
* **Angles** are in the model variable `config_model.layout3d_angle_unit`, Degrees (the default) or Radians; the
  readers return degrees, which the 3D scene model uses throughout (ADR-0119). Lengths are millimetres.
* **A mate places an object** by one formula: the object's world transform is `F · T(dx, dy, dz) · R · H⁻¹`, `R`
  the rotation (about Z, or X then Y then Z), `H` the source handle in the object's own frame, and `F` the
  destination handle's world frame when the mate takes the destination's coordinate system, else a frame at the
  destination's point with the axes of what the object is placed in: its mounting surface, or for an enclosure the
  layout space, so enclosure angles are absolute. So the source handle lands on the destination handle, offset and
  turned in the surface's own terms. Angles are counterclockwise about the normal everywhere, for macros and grids
  too (ECM-064 leaves the convention to us). The handle sets of each class are defined
  by the tasks that place them (T11.40, T11.41).
* **Macro variants** follow the schematic's variant parameter (`config_model.variant_parameter`): a letter
  selects that variant, a number n the n-th (1 is A), no value the default A.
* **Layout spaces are generated** into the schematic project: each `LayoutSpace` component becomes a layout space
  named after it, marked with the component so a later run replaces only it. One with an export path (its
  `ExportMacroPath` parameter, an absolute `.sschlm` file) is saved as a 3D macro with all its contents, its
  description and variant from `ExportMacroDescription` and `ExportMacroVariant`, after its contents are placed;
  a layout space without a path writes nothing, and an empty one is reported and not exported. Schematic
  generation does both after the pages; `config.generate_layout3d` does them on their own.

## Consequences

* The 3D layout is generated, not stored in the configurator; a regeneration replaces the generated layout spaces
  and keeps any other.
* What is placed where is decided by the shared readers and the one mate formula, so devices, rails and
  enclosures (T11.40, T11.41) differ only in their handle sets and defaults.

## Amendment (T11.40): enclosures, parts, panels, planes, areas and cut-outs

* **Generation walks the 3D structure parents first** (`config_layout3d_gen::generate`) and places each component
  in the generated layout spaces; what cannot be placed is a message and the rest is placed regardless.
* **Enclosures** need their dimension (height, width, depth) and become an enclosure with its body, door and
  mounting panel (`mechanics3d::enclosure`), named after the component, in the nearest layout space up the
  structure. Without a mate the first lies at the layout space's origin. A mate places its source handle, C1 to C4
  (the base corners counterclockwise from the front left), onto a destination handle of its discipline parent or of
  the component its target names: CUB1 to CUB4 of a placed enclosure (its base corners from the rear left, so
  C4 → CUB3 at 90° puts the new enclosure's rear wall against the right side wall of the one before, and C1 →
  CUB3 at 0° lines them up side by side). The angles are absolute, not relative to the enclosure before.
* **Several sockets**: a component may have several `Socket` parameters; an enclosure is mounted on by its panel
  through one and continues a chain through another.
* **Enclosure parts** are the enclosure's own items found by `Id` (or the component's name): Body, Door. **A
  mounting panel** in an enclosure is the enclosure's panel; one in a layout space (or a free mounting panel) is
  created with its dimension at its mate, coordinate or the origin.
* **Planes** are the mounting surfaces of their part found by `Id` (the first without one); **areas** are locked
  areas on their plane at their coordinate, of the `SupplementaryMap`'s type 1 (placement, the default) or 2
  (cut-outs); **cut-outs** take their shape from the `SupplementaryMap` (types 1 to 7) and their place from their
  coordinate or their mate's offsets from the surface origin. A cut-out in a locked-for-cut-out area is refused
  with a message, as the layout's own check refuses it.

## Amendment (T11.41): rails, ducts, busbars and devices

* **A plane in a layout space** (not below a part) is a mounting surface of an item already there, by its `Id`:
  a panel from a macro, say.
* **Mounting rails and wire ducts** need their length (`Dimension`); their profile is their `Width` and `Height`
  parameters, else 35 × 7.5 for a rail and 30 × 40 for a duct. Their handles are their corners on the surface, V1
  bottom left, V2 bottom right, V3 top right, V4 top left; V1 lies at their coordinate, or a mate (source V1 by
  default, onto the surface's origin V1 or another rail's or duct's corner) places it, turned by the dimension's
  angle or the mate's.
* **Busbar systems** need their length; their `SupplementaryMap` gives the holders (`holders`, at least 2),
  `startoffset` and `endoffset` (negative, from the end): the first and last holders' centres lie there and the
  others evenly between. Three bars 60 apart, 12 × 5, 30 off the surface; their coordinate is the first bar's
  start.
* **Devices** are boxes of their `Width`, `Height` and `Depth` (20, 50 and 50 by default), or the 3D macro their
  `Macro3D` names (relative to the macro folder), in the variant the variant parameter selects. A box's handles are
  C (its reference point, the bottom left of its back), M4 and M2 (the middles of its left and right edges); a
  macro adds its named mounting points, handles and base points. A device lies on the nearest carrier up the
  structure, a plane, a rail's top, a busbar's bar (`BusBarId`, the first by default) or the front of the part it
  is on, and is placed by, in order: a grid cell (`Grid`: handle, default G1, else M4; `<grid>:<x>:<y>` counted
  from 1; angle), a mate (on a rail by default its M4 onto its predecessor's M2), a coordinate (on a rail the
  distance of its M4 from the rail start), or next in line: on a rail its M4 onto the predecessor's M2, the first
  at the rail start (the middle of its left edge); on a busbar from the first holder on, a part that would overlap
  a holder going on flush after it. A device in a locked area is refused.
* **Device names** are their `DeviceTag`, else the component's name.

## Amendment 2026-12-24: parts, 3D macros and placement by other objects (T14.26)

This replaces what is said above about sizes, refusals and the export.

* **Parts come from the parts database.** `PartNumber` and `ArticleVariant` name a part; the parts a generation uses are
  copied into the project first, once, and assigned to the item unless its device has parts already. A part that does
  not exist is a message, and the object is placed by its own parameters.
* **An object's size** is its 3D macro's, else what the component says, else its part's. A part by the meter has its
  size across as height and its size off the surface as depth.
* **3D macros** are named by the component or by its part, for enclosures and free panels as for devices. The macro
  is placed by the lower left corner of the box around it. A stored enclosure that already has its mounting panel
  and devices keeps them; the model's panel component is then that panel.
* **`DrillingPatternVariant`** picks one of the part's drilling patterns by its variant or name. A cut-out of type 8 is
  a whole pattern by name, taken from the parts database when the project does not have it.
* **A door has two mounting surfaces**, *Outside* and *Inside*, for planes to name.
* **Areas and cut-outs** can be placed by a handle of any placed object, projected onto their surface. Areas turn by
  quarter turns only, since a locked area lies along its surface. A box's handles are now M1 (top), M2 (right), M3
  (bottom), M4 (left) and C.
* **Something placed relative to a component further on waits for it**, with everything it carries. Before, the order
  of the model's branches decided whether a marker was found.
* **Busbar systems** have 2 to 12 bars, a spacing and an angle. With `holders` 0 they have no holders of their own:
  devices with a `+` before their `BusBarId` are the holders, and the others line up between them. An offset moves one
  part; the ones after it stay in line.
* **Properties**: what a component gives by prefix or `PropertyMap` is set on what it was placed as.
* **Export**: `ExportMacroVariables` are properties the macro's topmost items get. The description is written in the
  project's source language.
