# Known Gaps and Open Questions

This file lists the places where detail was knowingly condensed, where the wording leaves an interpretation open, which
requirements still need a closer check, and, in section 8, where the program deviates from the specification. The portions
named here (`T14.n`) are those of [`../plan/phase-14.md`](../plan/phase-14.md); each settles what carries its number.

## 1. Tables summarized rather than reproduced

| Where | What is condensed | Portion |
|---|---|---|
| HDOC-052 | Per-report keyword lists of harness reports (grouped; per-report field lists still to be specified; T10.83 documents the registries' sets in docs/report-keywords.md, see section HDOC-051) | T14.24 |
| CLD-028, CLD-029, CLD-071 | Permission and role matrices of data management and web viewer | T14.31 |
| SYS-001…016 | OS / database / partner-version matrices given as structure plus representative versions | T14.5 |
| ECA-033 | Model-variable catalogue for fieldbus/PLC/office documents listed as one catalogue | T14.27 |
| ECT-009 | Tutorial chapters without step content (PLC code, office and diagram output) outlined only | T14.27 |

## 2. Stubs (thin detail or placeholder)

ECC-024 (form UI as XML description; see ECU), T14.26 · P3D-059 (viewer mode, little detail), T14.8.

## 3. Interpretations to confirm

| Where | Issue | Portion |
|---|---|---|
| HDOC-023 | Flags "unconnected wires" / "unconnected pins" may be swapped | T14.24 |
| PART-030, PART-036 | The VDMA 66413 import: the spec names the format and its mapping dialog but not the file's structure (elements, identifiers, value names); the import needs the published schema or a sample file before it can be written | T14.35 |
| ECM | 3D placement rotation direction differs between surfaces and macros/grid; import name conflict (index vs. overwrite) | T14.26 |
| MFG (busbar losses) | Formula reconstructed from stated inputs: R = (1/(σ·A))·(1+α·45 K), P = I²·R·l | T14.13 |
| ECF | `substring` end index treated as inclusive; `hash()` default inferred as MD5; `END_IF`/`ENDIF` both accepted | T14.27 |
| ECS-025 | Example output contradicts sort key; job status names compared case-insensitively | T14.27 |
| ECU | `freezeLeft`/`freezeRight` could be read as boolean or as counts (spec: integers) | T14.26 |
| TRN-018 | "One language (variable)" setting interpreted | T14.17 |
| HLIB | Default category tree (type > supplier vs. type + manufacturer); "DWF 2010" probably DXF | T14.25 |
| CLD (permissions) | Cell-level detail of matrices to be re-checked | T14.31 |
| SYS-021 | "Not permitted wins over Allowed" is a Seized Schematic decision | T14.32 |

## 4. Generated / generic content

* Technical-data grouping of part properties (PRPA) and parts-XML element nesting (FDEF) are keyword-based / our own design.

## 5. Not covered

* Harness cloud login (no requirement).
* Deliberately left out: a wire-processing interface, a legacy "Connections" tab compatibility setting, a multi-user monitor.

## 6. Naming to review

Some names that users type or scripts call are kept as compatibility targets. Each portion decides for its area whether
Seized Schematic keeps them for import compatibility or renames them.

| Names | Portion |
|---|---|
| AUTO action parameter names | T14.3 |
| ECS scripting method names (e.g. `getPlaceholders`) | T14.27 |
| Configurator file formats | T14.26 |

## 7. Requirements to check in depth

These requirements may state less detail than their subject needs (often renamed actions or methods, or generic
wording; occasionally a real omission). The portion compares each with what is built, and gives it a row in section 8 when
something is missing.

| Portion | Requirements |
|---|---|
| T14.3 | API-001 · API-033 · API-049 · API-055 · AUTO-045 · AUTO-046 · AUTO-047 · AUTO-049 · AUTO-055 |
| T14.17 | TRN-032 |
| T14.23 | HPRJ-032 · HPRJ-065 · HPRJ-078 · HWS-029 |
| T14.24 | HDOC-022 · HDOC-037 · HDOC-065 · HDOC-070 |
| T14.25 | HLIB-016 · HLIB-048 · HLIB-060 · HPRT-012 · HPRT-013 · HPRT-017 · HPRT-038 |
| T14.26 | ECC-009 · ECC-010 · ECC-011 · ECC-025 · ECC-036 · ECM-025 · ECM-028 · ECM-037 · ECM-039 · ECM-041 · ECM-048 · ECU-001 |
| T14.27 | ECA-021 · ECA-050 · ECA-056 · ECA-057 · ECA-062 · ECA-068 · ECF-020 · ECF-022 · ECF-032 · ECF-050 · ECS-004 · ECS-006 · ECS-007 · ECS-028 · ECT-008 · ECT-009 · ECT-019 · ECT-029 · ECT-030 |
| T14.28 | BLD-001 · BLD-023 · BLD-042 · BLD-044 · BLD-051 |
| T14.30 | CLD-007 · CLD-008 · SYS-016 |
| T14.31 | CLD-051 · CLD-070 · CLD-078 |
| T14.32 | SYS-017 |

## 8. Implementation decisions that deviate from the spec

The rows are in [`gaps/`](gaps), a file for each portion (`t14-22.md`), so that portions working at the same time do not
meet in one table. Rows decided before the portions began are in [`gaps/decided.md`](gaps/decided.md). A portion changes
its own file only; a row it settles as `Decided` stays there. A portion without a file starts one with the same head.

Every row has a state:

* **Decided**: a deliberate replacement, or something without a meaning in this program, that still meets the Acceptance of
  the requirement. The row gives the reason and stays.
* **Open T14.n: IDs**: something the requirements ask for is missing. The named requirements have a part left (or the whole)
  under that portion in the mapping of `phase-14.md`, so the progress numbers do not count them as delivered. For the
  other requirements in the first column, the row names nothing that is missing.

When a gap is closed, delete its text. If nothing of the row is worth keeping as a reason, delete the row; else make it
`Decided`. Take an ID out of the state, and its `~` out of the mapping, once nothing of that requirement is missing.
`tools/check_plan.py` fails when a row has no state, an open row is in another portion's file, an open ID is not in the mapping under its portion, or a portion is
ticked while it has open rows. Escape a `|` inside a cell as `\|`.
