# ADR-0237: Enclosures from their catalogue parts

**Status:** accepted (2026-12-24) · **Spec:** P3D-014…016, P3D-032, P3D-042, PART-022, PART-031, FDEF-084…087 (T14.8) ·
**Builds on:** ADR-0128 (device logic), ADR-0236 (3D commands)

## Context

An enclosure's part lists its doors, mounting panels and locked areas in tables. The spec names their columns, not what a
position counts from or what an empty value means.

## Decision

* **One coordinate system.** Positions count from the lower front left corner of the enclosure, X to the right, Y to the
  rear, Z up, and name the lowest corner of the door or panel. A value left out centres it on its wall. A panel's front
  looks into the enclosure; its angle turns it about its middle.
* **What is missing is generated.** Without doors one covers the front, without panels one stands on the rear wall, in the
  sizes typed enclosures have. A door or panel whose part has no size fills its wall.
* **A 3D macro draws the whole enclosure**, so the tables are not read then. Accessories still come with it.
* **Locked areas** marked as front lie on the outside of the first door, the others on the first mounting panel. Type 1
  keeps cut-outs away only. A housing placed as a device has them on its front.
* **Doors, panels and placed accessories are items with parts of their own**, so the lists count them. The rails of a
  busbar adapter are not: they belong to the adapter, and only take their profile from their part.
* **Accessories** come along when the project adds required accessories on insertion. One with an accessory placement
  stands on its base point: the one of that name in the macro, else the automatic one, which is computed and not stored.
  An accessory that cannot be moved is attached to the enclosure.
* **What came with the part is marked** (`equipment3d`). Exchanging the part replaces exactly that; doors and panels that
  both parts have stay the same objects with all that is mounted on them.

## Consequences

`seized_core::catalogue3d` builds enclosures for placing and for exchanging. Enclosures placed before have no marks: their
exchange takes one door and one mounting panel as those of the part, as it did.
