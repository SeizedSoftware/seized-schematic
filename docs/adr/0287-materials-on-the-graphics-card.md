# ADR-0287: Materials are lit per pixel, on the graphics card and in exported images

* Status: accepted
* Date: 2026-12-24
* Task: T14.25 (spec HLIB-038, HPRJ-075)
* Replaces: the rendering of materials in ADR-0164; its styles, assignments and own copies stay
* Builds on: ADR-0118 (3D viewport), ADR-0245 (part models)

## Context

ADR-0164 folded a material into one colour per body and baked its diffuse map into the colours of the body's vertices. A
cuboid has eight vertices, so an image on it could not be recognized. Specular colour, normal maps and reflection maps
were stored but had no effect. HLIB-038 wants colours and textures rendered.

Images of the 3D view are also made without a graphics card: exported images and work instructions. They must show what
the view shows.

## Decision

* **A mesh carries its material** as a `Surface`: the four colours, the exponent, the images, and where the body's own
  coordinates lie.
* **Every pixel is lit.** Its colour is the diffuse colour under the headlight, at least the ambient colour, times the
  image; plus the emissive colour; plus the specular colour times highlight and mirrored surroundings.
* **Images are laid on by box mapping in the body's own coordinates.** The face's normal chooses the plane, one image
  covers 100 mm. An image moves along with its body, and a mesh needs no texture coordinates, which imported geometry
  rarely has and cut bodies would lose.
* **A normal map** turns the normal along the image's directions. **A reflection map** is a panorama, its width once
  round the horizon and its height from top to bottom.
* **The sum exists twice**, in the view's shader and in `Surface::lit`, which the image export and the editor's preview
  use. A test draws the same bodies both ways and compares the pictures. It needs a Vulkan device, so it is run by hand,
  as the other tests of the card.
* **The export uses the view's headlight** for all bodies, so that a picture is as bright as the view.
* **Bodies without a material** keep their pipeline. Images are shared between the bodies that show them, with smaller
  copies for bodies far away.
* **Bundles, cables, wires and surface protections** take a material as placements do. A surface protection shows its
  own, else its part's. A placed part shows each body's material from the part's 3D window, inserted items included.
* New materials start with a faint highlight. The white one of ADR-0164 would bleach every body now that it is drawn.

## Alternatives considered

* **Texture coordinates per vertex.** Exact for files that bring them. Every other source of meshes would need an
  unwrapping of its own, and the images are chosen by the user, not by the file.
* **A physically based model** (metalness, roughness). The spec names the fields of the older model, and files of other
  programs carry them.

## Consequences

* An image runs through a bent bundle in straight lines, as if the bundle were cut from a block. For the fine, even
  patterns of sleeves and tapes this does not show; for lettering it does.
* Exported model files (STEP, glTF, …) hold no materials, as before.
