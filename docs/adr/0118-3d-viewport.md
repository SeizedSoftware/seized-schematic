# ADR-0118: The 3D viewport

**Status:** accepted (2026-11-20) · **Spec:** P3D-008, P3D-009, GED-050, UI-051, UI-013 (viewing angle) · **Needed
by:** every Phase 8 task that shows a layout space (T8.2 onwards)

## Context

Phase 8 adds layout spaces: enclosures, mounting panels and devices in 3D. Everything there is seen and picked
through one viewport. The program draws with eframe 0.37, whose default renderer is wgpu: the app already owns a
wgpu device, queue and surface. egui offers *paint callbacks* (`egui_wgpu::CallbackTrait`) that get that device in
a `prepare` step, with a command encoder, and draw into egui's own render pass in a `paint` step.

egui's render pass is created by eframe with the window's settings: by default no depth attachment and one sample.
A 3D scene needs a depth buffer, and UI-051 lets the workstation choose 1, 2, 4 or 8 multisampling samples, which
must not depend on the main window's settings or need a restart of the program.

Navigation (P3D-008, P3D-009) must be testable: a box orbited, panned and zoomed; NW isometric reached with and
without animation; a cube corner giving an isometric view. Tests run headless, without a GPU.

## Decision

### Drawing: an offscreen target per viewport, blitted by a paint callback

* The viewport is an egui widget that adds an `egui_wgpu::Callback`.
* In `prepare` the callback renders the scene **into its own colour texture**. It has its own depth buffer and its
  own multisampled attachment at the sample count UI-051 sets, resolved into a single-sample texture of the
  viewport's size in pixels. The textures are kept in the renderer's callback resources and rebuilt only when the
  size or sample count changes.
* In `paint` a small pipeline draws that texture as a full-viewport quad into egui's pass, in egui's target format
  with one sample. egui's pass is not changed: no depth buffer and no MSAA for the whole window.
* **The background** (P3D-008: one colour, or a vertical gradient from shading background 1 at the top to 2 at the
  bottom) is the clear of the offscreen pass followed by a full-screen gradient quad drawn without depth writes.
* **One scene renderer:** triangle meshes with per-mesh colour, flat shaded by a fixed headlight. Wireframe, sorted
  transparency and the simplified representation come with the tasks that need them (T8.5, T8.11); the pipeline is
  built so that they are further passes, not a second renderer.

### The camera: CPU math in seized-geom

* `seized_geom::view3d` holds `Vec3`, `Mat4` and the `Camera`, without dependencies, as the rest of seized-geom.
* **Orthographic projection.** The camera has:
  * a target point;
  * a view direction, given by **azimuth** (degrees, counter-clockwise from +X about +Z) and **elevation** (degrees
    the view looks down, positive downwards);
  * a **scale** in mm per pixel.

  Panel building is read in true dimensions, so there is no perspective.
* **Coordinate system:** right-handed, Z up, in mm (ADR-0119 adopts it for layout spaces).
* **Viewpoints (P3D-008):** the six orthogonal views and the four isometric ones. The isometric views look from the
  compass direction, south being −Y and west −X, and are **tilted 60° downward**, as the spec says.
* **The navigation cube's 26 regions** are the 26 directions with components in {−1, 0, 1}, not all zero:
  * the 6 faces are the orthogonal views;
  * the 8 corners and 12 edges are the 20 isometric ones.

  A region's view looks *from* that direction toward the target. A corner keeps the 60° tilt of the named isometric
  views. An edge looks from its direction, horizontally for a vertical edge, else tilted to the edge's angle.
* **Navigation:**
  * *orbit* changes azimuth and elevation by pixels dragged, elevation clamped to ±90°;
  * *pan* moves the target by pixels times scale, in the view's right and up directions;
  * *zoom* scales by a fixed step per wheel notch, keeping the point under the cursor fixed (zoom in and out
    commands keep the origin fixed);
  * *rotate by 90°* turns about the view axis or about X, Y or Z (P3D-009's triangle and arrow buttons).
* **Animation** interpolates azimuth (the shorter way round) and elevation over a fixed duration. Without
  animation the camera jumps. Both end at the same camera, which is what P3D-008's acceptance checks.
* **Picking:** a ray from a viewport point (orthographic: a fixed direction from the point on the near plane),
  tested against axis-aligned boxes. The bounding volume hierarchy over a layout space's items comes with T8.6 and
  uses the same ray.

### The navigation cube and the status bar

* **The cube** is drawn with egui's painter over the viewport (top right), projected with the camera's rotation.
  * Its faces are coloured by axis: red X, green Y, blue Z.
  * Hits are resolved on the CPU: the 3×3×3 grid of the cube's surface gives the region.
  * The size setting (five sizes, very small to very large) scales the cube and its buttons together.
  * The home button and the triangle and arrow buttons are egui buttons around it.
* **The viewport's status bar** shows the viewing angle (azimuth and elevation) and a drop-down of the ten named
  viewpoints. It also has the "rotate viewing angle" mode, in which a left drag orbits.

### Settings

* **Per user (GED-050, P3D-009):**
  * shading backgrounds 1 and 2;
  * the middle-button mode: "pan, Shift rotates" (default) or "rotate, Shift pans";
  * "rotate when changing viewpoints";
  * the colours of collisions, of the mounting surface placed on, and of the copper bundle a busbar being placed joins;
  * what a simplified layout space reduces (ADR-0139);
  * navigation cube visible and its size;
  * the home view.
* **Per workstation (UI-051):** available graphics performance (Low, Medium, High, Very high = 1, 2, 4, 8 samples)
  and "increase detail of 3D models". The settings dialog enables the latter only at Very high. Viewports read the
  sample count when they open.

### Rejected

* **three-d, kiss3d or bevy.** They bring their own window, event loop or second wgpu instance, while egui owns the
  window.
* **eframe's glow backend.** It is not eframe's default, and a second renderer path would be needed for 3D.
* **Drawing straight into egui's pass.** It has no depth buffer, and enabling depth and MSAA for the whole window
  would tie UI-051 to a program restart and cost every 2D frame.
* **GPU id-buffer picking.** It needs a read-back each pick, and cannot be tested headless.

## Consequences

* Navigation, viewpoints, cube regions and picking are unit-tested in seized-geom. The app tests drive the
  viewport's input handling with egui_kittest. The GPU path runs only when a wgpu device exists, and it is looked at
  in the real app.
* Each open viewport keeps three textures of its size: colour, depth and the multisampled attachment.
* The scene a viewport draws is a list of meshes with transforms and colours. Layout spaces (T8.2) and part models
  (T8.3) fill it. Until then the viewport shows a reference box.
