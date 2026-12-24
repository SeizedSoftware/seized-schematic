# ADR-0248: A model view's windows, schemes and elements

**Status:** accepted (2026-12-24) · **Spec:** P3D-049 to P3D-053, P3D-057, P3D-058, AUTO-045 (T14.12) ·
**Builds on:** ADR-0124 (model views), ADR-0036 (property arrangements)

## Context

A model view's frame was typed, its items came from an action parameter, its labels were a list of properties, and its
texts moved by typed offsets. Drilling views and copper unfolds shared one dialog with it. An element of a view did not
know which 3D item it shows, so nothing led from a device to its drawing.

## Decision

* **One dialog for new and existing views.** The tool only collects the frame, then the dialog opens, and OK inserts and
  draws the view in one step. Cancel leaves nothing behind. The kind of view decides which fields show.
* **One manager for each kind**, the same window opened by three commands. The tree has the layout spaces, their views and
  the page of each. Views are numbered together, since names are unique in the project whatever the kind.
* **Each line and text of a view names its item.** From that follow Go to in both directions, the highlighting of a
  device in a view, and moving an item's texts together. A shaded or drilling view has elements for no single item: the
  view as a whole stands for them.
* **Labels are property arrangements.** The Display tab is the one of a component, with a project's named arrangements. A
  view keeps its own one or names one of the project.
* **Item labeling and item selection are schemes of rows**, each for a kind of item, a function definition or a category
  of them. The first row that fits an item counts. "From layout space" takes the arrangement of the layout space.
* **An empty selection scheme means "chosen by hand".** Show/hide starts from what the scheme hides, and OK stores the
  list and clears the scheme, so a later change of the scheme does not undo what someone hid.
* **In the tree of 3D objects a tick stands for the level**, in the list for the single object.
* **Imported meshes get outlines.** Where a mesh has no B-rep edges, its borders, its creases of 30° and more and its
  silhouette are drawn, after joining equal positions. Triangles of a smooth face are not.
* **Settings live where the property catalogue puts them.** The keys are those of PRPB-025, so the property tables, reports
  and scripts read them.

* **Drilling views and copper unfolds label items too** (MFG-017, MFG-030), with the same schemes and moved texts. An
  unfold takes only busbars and copper bundles, and needs at least one. Fields without effect on a kind are not shown.
* **Colours are the palette's.** An element's colour is an index (ADR-0008), so the project's line colours and the
  shades of a shaded view are the nearest palette colours. Stored as RGB they were drawn white on white.
* **Edges of one item behind each other are one line**, and an edge seen end-on is none.

## Consequences

* The description is one text, not one per language: PRPB-025, a core requirement, gives it the type text, while P3D-050
  asks for several languages.
* The former label list of a view is gone. Labels come from schemes only.
* `model_view::update` and `outdated` take a `Context`, which carries the models, formats, look and schemes. A reader
  added later is one more field.
