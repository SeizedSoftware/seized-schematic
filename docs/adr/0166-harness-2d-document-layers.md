# ADR-0166: Layers of harness 2D documents

**Status:** accepted (2026-11-24) · **Spec:** HDOC-006, HDOC-044 (T10.62) · **Builds on:** ADR-0008 (layers),
ADR-0158 (nailboards and cable drawings)

## Context

A nailboard or cable drawing has layers of its own (HDOC-006). Each layer has:
* a Visible and a Selectable toggle;
* an order, where a higher layer overlaps a lower one;
* a default layer, for an element whose type is associated with no layer;
* type associations, which put a newly placed element on its layer, and which the Sort command reapplies to every
  element.

Z-order commands (HDOC-044) move an element only within its own layer.

The page model already has layers (ADR-0008). They are project-wide, keyed by number, and carry formats: colour,
line type and font. They have no order, no default and no type associations, and every page of the project shares
them. A nailboard's layers belong to that one document. Two nailboards may order the same names differently.

## Decision

* **A 2D document's layers are objects under the document** (`harness_board_layer`). Each holds:
  * a name;
  * an order;
  * Visible and Selectable;
  * Default;
  * its associated element types, which are drawn shapes, texts, dimensions, images and connectable object symbols.

  An element names its board layer by id in `harness_board.layer`, beside its ADR-0008 layer. The project layer
  still gives it its format; the board layer gives it order, visibility and reach.
* **Assignment happens in the commit's derived stage.** An element inserted on a 2D document's page without a board
  layer gets its type's layer, else the default layer, in the same step. Every tool that places elements is
  covered, and none of them knows about board layers. Sort reassigns every element of the page by the
  associations and overwrites manual assignments.
* **Drawing order is board layer order first, then the page's stack order** (GED-026). The arrange commands keep
  moving stack order as they do, and the layer rank keeps an element among its own layer's elements. HDOC-044 needs
  nothing more.
* **Visibility and reach are applied by the scene.** A hidden layer's elements are not drawn. An unselectable
  layer's elements are drawn but out of reach, as the tree's per-element states (T10.61) are.

## Alternatives considered

* **Reuse the project layers, with order, default and associations added to them.** Every page of every project
  would carry ordering semantics it does not want. A nailboard's layer set would also leak into the schematic's
  layer tree.
* **Assign layers in each placing tool.** Every current and future tool would have to know about board layers. The
  derived stage covers them all at once and runs inside the same undo step.

## Consequences

* A page outside a harness 2D document never has a board layer, so its drawing and arrange behaviour are unchanged.
* Deleting a board layer moves its elements to the default layer. The default layer cannot be deleted.
