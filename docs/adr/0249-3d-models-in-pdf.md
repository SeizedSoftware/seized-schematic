# ADR-0249: 3D models in PDF files, and what the files are named

**Status:** accepted (2026-12-24) · **Spec:** PAGE-045, PAGE-046, PAGE-047 (T14.12) ·
**Builds on:** ADR-0015 (PDF writer), ADR-0245 (drawn models)

## Context

A PDF export shall take 3D models along. PDF knows two formats for them, U3D (ECMA-363) and PRC (ISO 14739). No Rust
library writes either. krilla, which writes our PDFs, has no 3D annotations.

## Decision

* **U3D, written by ourselves** (`seized_io::u3d`). Its specification is free to read. Only the part a scene of coloured
  bodies needs is there: nodes, shadings, materials, and complete base meshes without levels of detail. A model placed
  several times is in the file once. Each body has the name of its item, so a reader's model tree can be used.
* **Each layout space gets a page of its own** at the end, with a picture of it, and the model over the picture. The model
  starts at a click. Most PDF readers cannot show 3D content; they show the picture.
* **The annotation is added in the incremental update** that already adds the red frames of jumps.
* **Pages bring the models their views show, layout spaces the pages that show them.** Which of the two an export starts
  from is given by the command, not by what happens to have the focus.
* **PDF/A leaves the models out**, as it allows no 3D content.
* **File and folder names are block formats** of the page or the layout space. The slashes of separators part folders,
  those in property values do not. Pages with the same name go into one file, so a format decides how a project is split.
* **A model is in each file with a page that shows it**, else in a file of its own.

## Checks

The number compression is tested against a decoder written from the specification. The same decoder, written a second time
outside the program, reads both our files and sample files of the format's public reference implementation. **No file has
been opened in a reader with 3D support**: none runs where this was built. The camera's axes follow the PDF specification,
read as a rotation: with Y up and Z into the picture, X points to the left.

## Consequences

* Texts, lines and the material images of the 3D view are not in the model, only surfaces and colours.
* The scheme's former switches "one file per page" and "sub-folders" are replaced, not converted.
