# ADR-0313: Exchange files checked with other programs

**Status:** accepted (2026-12-23) · **Spec:** PAGE-027, PAGE-041, PAGE-047, P3D-047, MFG-014, MFG-019, MFG-040, SYS-008,
ECM-025 (T14.34) · **Amends:** ADR-0035, ADR-0142, ADR-0143, ADR-0161

## Context

Our writers were tested with our readers, and some once by hand with another program. A fault that writer and reader
share stays hidden that way, and nothing noticed when a file that was once good no longer was.

## Decision

* **Two ignored tests write the files** (`app/ui_tests/exchange_files.rs`): the pilot cabinet, wired and laid out in 3D,
  with pictures and a cut-out of each kind added, in every format, version and option that changes a file's structure;
  the delivered sample projects as PDF and DXF, for their symbols, forms and Cyrillic texts.
* **`tools/validate/validate.py` opens them with other programs**, all free:

| Files | Read by | Checked |
|---|---|---|
| PDF/A-1b | veraPDF (container) | the whole profile |
| PDF | qpdf, Poppler | structure, tables for quick web display, protection, text |
| DXF, R12 to R2018, NC-DXF | ezdxf, strict | nothing to repair, the same texts in every version, pictures found |
| STEP, five protocols, design space | Open CASCADE | valid closed solids, size |
| IFC 2x3, 4, 4.3 | IfcOpenShell | schema and its rules, size |
| glTF | Khronos validator | no message at all, size |
| VRML | VTK | size |
| AutomationML of the enclosures | xmllint | CAEX 2.15 schema |
| XLSX | LibreOffice, openpyxl | the same cells in both |
| BMP, GIF, JPG, PNG, TIFF | ImageMagick | format and size |
| SVG of the web viewer | librsvg | draws |

* **Size means millimetres of the enclosure**, in the unit and direction the format prescribes. Validators do not see
  a cabinet that is a thousand times too large.
* **`validate.yml` runs both every Monday**, and on a pull request that changes the checks. It also runs
  the data sources on PostgreSQL and SQL Server 2022, and the parts database, the dictionary and project management on
  SQL Server. The owner accepted Microsoft's licence terms for that container on 2026-12-24. A failure opens an issue.
* The versions of the programs are pinned, as far as pip, npm and a container give them.

## What the first run found

* PDF/A export failed as soon as a page had a picture, since every picture was written with a transparency channel. In
  PDF/A pictures now lie on white.
* PDF files for quick web display had wrong counts in their hint tables and no entry for the bookmarks.
* DXF drawings with a picture could not be read; NC-DXF needed repairs.
* glTF and VRML had the wrong unit and direction, and the glTF import the wrong unit.
* The enclosure machining file was no valid CAEX.
* Values, empty results and the login of SQL Server data sources were wrong (ADR-0183).

## Not checked

* **SQL Server's named instances and the operating system's login:** its Linux container has neither.
* **OpenID Connect:** nothing in the program signs in with it yet; T14.30 builds it and adds the check.
* **DWG:** needs the ODA converter (ADR-0017), whose terms have to be accepted too.
* No CAD system, building model program or machine has opened a file; T14.35 is about those with a counterpart.

## Consequences

* A new exchange format needs its files in the export test and a check in `validate.py`.
* Transparent parts of a picture hide what lies below it in PDF/A.

## Amendment (2026-12-24, T14.30)

The weekly run also signs in to the server with an account of Keycloak, an OpenID Connect provider
(`tools/validate/openid.py`, [ADR-0302](0302-openid-connect.md)).
