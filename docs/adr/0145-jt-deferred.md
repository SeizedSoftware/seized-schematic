# ADR-0145: JT waits for reference files

**Status:** accepted (2026-11-20) · **Spec:** P3D-047~, P3D-048~ (T9.7) · **Builds on:** ADR-0120 (part models and
STEP), ADR-0143 (3D exchange)

## Context

P3D-047 and P3D-048 name JT beside STEP, VRML and IFC for 3D export and import. Phase 8 left JT to Phase 9 because no
open Rust JT library exists (ADR-0120). The Phase 9 plan proposed a reader and writer of the tessellated subset of
ISO 14306: the logical scene graph and the triangle-strip shape LOD segments.

Investigating the task found three obstacles:

* **No implementation to build on or compare with.** No Rust crate reads or writes JT (crates.io holds only unrelated
  crates of that name). No open-source JT toolkit is available in the build environment either.
* **No reference files.** No JT files written by a CAD system are available to test a reader against, and no reader is
  available to open a file we write.
* **The tessellated subset is not small.** Shape LOD data in JT 8 to 10 is stored through the format's own integer and
  float codecs (bit-packed, arithmetic, and quantised vertex and normal coding), inside zlib-compressed segments with
  element and property tables. Real files use them. A writer could choose the uncompressed codec, but a reader has to
  decode what CAD systems write.

Code written from the specification alone, with nothing to test it against, would pass only its own round trip. That is
exactly the failure the rest of the exchange work avoids. The PLC, IFC and STEP writers were each checked against a
published schema and a reader. A JT import that silently misreads real files is worse than a refusal naming the reason,
which the application gives today (`export3D` and `import3d` refuse JT, naming Phase 9).

## Decision

* **JT is not built until reference material is available.** That means JT files from at least two CAD systems,
  covering JT 9 and 10 with compressed shape LODs, and a JT viewer or toolkit to open what we write.
* **T9.7 stays open in the plan, marked blocked.** P3D-047~ and P3D-048~ stay assigned to it.
* **The refusal stays as it is.** It now names this ADR instead of the phase.
* **Format for a later start:** when the material exists, the work follows the plan's original scope. A reader and
  writer of the tessellated subset in `seized-geom`/`seized-io` produces the meshes STEP import and the 3D export
  already use.

## Consequences

* Users needing JT convert through a third-party tool to STEP, which imports, or from our STEP or glTF export.
* KNOWN-GAPS keeps JT listed as not built, with the reason.
