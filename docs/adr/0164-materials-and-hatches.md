# ADR-0164: Materials and hatches

**Status:** accepted (2026-11-23), rendering replaced by ADR-0287 · **Spec:** HLIB-038, HLIB-039, HPRJ-075, HDOC-045 (T10.29) · **Builds on:** ADR-0118
(3D viewport), ADR-0153 (harness library), ADR-0160 (library part windows)

## Context

The harness library has a style library of materials and hatches:

* Materials colour 3D objects: diffuse, ambient, emissive and specular colour, specular exponent, transparency, and
  diffuse, normal or reflection maps.
* Hatches draw paths in 2D documents: outline shapes along the path, a baseline, and up to two hatch lines.

Both are assigned by reference. They can be changed where they are used "without changing the library":

* in the project environment for materials (HPRJ-075);
* per drawing for hatches (HDOC-045).

The 3D viewport (ADR-0118) draws flat-shaded triangles with one colour per vertex. It has no texture coordinates,
samplers or per-material state. The core crates do not decode images; the app and seized-io do.

## Decision

### Styles are library objects, assignments are references with an optional own copy

* **Each material and hatch is one object** under the library's database root:
  * a material is `harness_material`, a hatch is `harness_hatch`;
  * its definition is stored as JSON, and its name is unique per kind;
  * texture images are embedded in the material as base64, so a library stays one portable file.
* **Assigning stores the style's name** on the assignee:
  * on a 3D window object (primitive or imported geometry);
  * on a surface protection part, through its `harness_material` and `harness_hatch` fields;
  * on a document object.
* **Editing in a document gives the object its own copy** of the definition, as JSON on the object. Resolution reads
  the object's own copy first, then the named library style. Reset removes both: the object goes back to its default
  look.
* **Edit, Copy and Delete** act on the library object:
  * Copy gives a free name ("… copy", "… copy 2").
  * Delete leaves assignments naming a missing style. Those show the default look until reassigned, as a formula naming
    a removed property shows nothing (ADR-0163).

### Rendering

* **Colours:**
  * A material's diffuse colour, lit by the viewport's headlight, is the mesh colour.
  * Emissive colour is added, and ambient colour sets the minimum brightness.
  * Transparency becomes the colour's alpha.
  * Specular colour and exponent are stored and shown in the editor's preview, but not lit. The headlight shader has no
    highlight term.
* **Diffuse maps are baked into vertex colours.**
  * The mesh gets per-vertex colours: each vertex samples the image by box mapping. The face normal picks the
    projection plane; the image is wrapped once per 100 mm.
  * Normal and reflection maps are stored and listed, but not drawn.
  * The app decodes images (it depends on `image`); the geometry crate only samples decoded pixels.

### Hatches are generated shapes

A hatch is turned into page shapes along a path of a given width:

* outline shapes (circle, square, triangle or line) every *distance*, offset from the path;
* a baseline from each shape to the path;
* up to two line families, each at its angle, spacing, thickness and offset, clipped to the band around the path.

The editor's preview is the same generation over a straight path standing for the rectangle.

## Alternatives considered

* **A textured GPU pipeline** (UVs per vertex, a texture and sampler bind group per material, draws grouped by
  material): the faithful rendering. It is the larger change and cannot be checked without a GPU in CI. Baking keeps the
  one vertex format and is exact where meshes are fine enough. A pipeline can replace baking later without changing the
  stored materials.
* **Materials as object properties only** (no library objects): every assignment would repeat the definition. Then
  editing a library style could not reach its users, and the spec's Edit, Copy and Delete in the style library would
  have nothing to act on.

## Consequences

* Coarse meshes show only a texture's colours at their corners. A cylinder's sides show the image along its height; a
  cuboid's faces show it at their eight corners only.
* Specular highlights, normal maps and reflection maps have no visible effect until the viewport gains lighting
  models. KNOWN-GAPS lists this.
