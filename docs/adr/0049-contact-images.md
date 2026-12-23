# ADR-0049: Contact images

**Status:** accepted (2026-11-10) · **Spec:** EDT-007, EDT-015, EDT-017, EDT-019, DEV-053, DEV-057, MD-020, MD-021,
GED-048 · **Builds on:**
ADR-0048 (device cross-references), ADR-0019 (property arrangements), DEV-056 (automatic path coordinates)

## Context

Instead of a list of references, a device's main function (typically a coil) may show a *contact image*: its other
functions with their connection point designations and locations, normally open contacts on one side of a cross,
normally closed ones on the other (EDT-007). The project gives defaults for images on components and in paths
(EDT-017); a component may override them (EDT-019, DEV-057). Coils get an image on insertion.

## Decision

* **Derived like cross-references.** The image is laid out when the page is drawn, from the document as it is, so it
  needs no updating:
  * `contact_image::entries` collects every other multi-line function of the device, placed or not. They are ordered
    by `xref::sort_for_list`, the same order as a main function's list: numeric designations first, then
    alphanumeric, empty last.
  * `contact_image::layout` places them about an anchor.
  * The scene draws the result on the new standard layer 305, *Property placement.Cross-reference*, which the
    cross-reference placeholder also uses.
* **Stored per function, defaulted by role.** A function's `contact_image` holds its settings as TOML: alignment
  (in path or on component), align automatically or an X/Y offset, user-defined, and its own options. Without one, a
  main function whose definition reports as a coil has the default image in its path. That is EDT-007's "coils get
  theirs on insertion", without writing anything, so every existing coil has one too. `none` removes a coil's image.
* **One layout, with options.**
  * Normally open entries (and anything not a closed or change-over contact, by its function definition) go left of
    the cross's vertical line; closed and change-over entries go right of it, or below a horizontal line with
    *arrange vertically*.
  * Each entry reads `designations reference`, or `reference designations` with references on the left. The left or
    right designation can be hidden, and closed entries can be underlined.
  * *Tabular form* heads the sides with the project's labels; *own cross-reference* puts the main function's
    location on top. *Symbols* draws each entry's contact-image variant (else variant A) at half size.
  * The cross is as long as the entries need, or the project's width and height without a variable length.
  * The whole image turns about its anchor by the rotation angle.
* **Where it goes.** On a component it sits below the insertion point. In a path it sits at the plot frame's
  automatic text height (DEV-056: the foot of the path) in the component's column. A user offset overrides both.
* **The list gives way.** A main function with a contact image shows no automatic cross-reference list; its manual
  cross-reference stays.
* **Symbols** (MD-021). A symbol variant may hold a default contact image (alignment and position only), set with
  *Contact image…* in the symbol editor and stored on its variant page. A component without its own image takes its
  variant's, then a coil's default.
* **Rotated designations** (MD-020, GED-048). A placeholder may carry a second, rotated placement. On a symbol page it
  is a second placeholder element flagged as rotated, read back onto its property's placeholder; arrangements keep
  it. The starter symbols' designations get one, turned 90° beside the conductor. The project setting *Display
  rotated connection point designation* uses it. Symbol pages show either set of placements (placing a property in
  the rotated view makes a rotated one), or the placed properties as numbers, which print the same way.
* **Options resolve once** (EDT-019): `Project::options` returns the component's own options when it is user-defined,
  else the project's defaults for its alignment. The component dialog's Display tab has a *Contact image* part with
  New (per alignment), Delete, position, user-defined and the options.

## Alternatives considered

* *Storing the image in the property arrangement* (as DEV-053 suggests): the arrangement is only stored once the user
  changes it. The image would then force every coil into a user-defined arrangement, or need a second default path.
  A property of its own keeps both independent.
* *Writing a coil's image on insertion:* only new coils would have one, and copies and imports would need care; a
  default by role covers them all.
* *Entries as separate objects:* nothing about an entry is edited on its own; it is a view of the device.

## Consequences

* The Display tab has three parts: Components, Connection points (designations and descriptions only) and Contact
  image.
* Existing projects keep their copies of the starter symbols, so rotated placements reach them only through a symbol
  update.
* Remainders:
  * Phase 5: part numbers and part types in images, the embedded (form-based) image, and ordering by the device
    definition.
  * T4.27 (done there): the motor protection switches' default image. A definition says so with
    `contact_image` (`Definition::contact_image`, true for every coil); the motor overload switch groups set it.
  * T4.14: rotated designations for the terminal and pin designation property.
