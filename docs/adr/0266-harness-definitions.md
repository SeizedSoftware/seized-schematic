# ADR-0266: Harness definitions on pages and their exchange

**Status:** accepted (2026-12-23) · **Spec:** CAB-070, CAB-071, CAB-073…075 (T14.18) · **Refines:** ADR-0111 (wire
harnesses and cable units)

## Context

ADR-0111 created definitions in the wire harness navigator only. The navigator was a tree without filter, list or the
parts below a harness. The synchronization window showed the changed properties of an item in one text.

## Decision

**A definition is a box.** It can be created in the wire harness or device navigator and drawn on a page from there, or
placed as a symbol from the insert center. Both give the same function. Its size is that of
the drawn rectangle, a placed symbol starts with a default size.

**The navigator** uses the shared pieces of the other navigators: filter schemes, quick input, tree and list, revision
markers. Below a harness it has levels for its components, their accessories and the part sources and targets. The last
two come from the allocation stored on the part reference.

**The Wire harness tab** holds what is special to a definition: the name, the engraving text and the mounting site, the
last two with the values entered before. Everything else is on the tab every function has.

**Options.** Bill of materials, labelling and manufacturing data share one meaning of "harness components: all, only,
none", and each has its own setting. A connection's part follows the harness of the connection.

**Synchronization** has one column per property. The user chooses the columns, a tooltip shows the value of the project
and of the file, and the rows are filtered by filter schemes. Export takes the selection of the navigator or the graphical
editor, or the entire project.

**The file** stays the program's own JSON of ADR-0111. The harness workspace reads and writes it, so the round trip with
a harness design tool works inside the program. The specification names no format of another tool. Reading one needs its
published schema and sample files, which the project does not have.

## Alternatives considered

* *A symbol drawn in a library as the only form:* a harness surrounds devices, so its size differs each time.

## Consequences

* A harness design tool needs a converter from and to the JSON file.
