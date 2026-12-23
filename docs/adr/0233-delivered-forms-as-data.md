# ADR-0233: Delivered forms and plot frames for every report type

**Status:** accepted (2026-12-23) · **Spec:** MD-025, RPT-015, RPT-016, FDEF-047, FDEF-050, GED-087 (T14.7) ·
**Builds on:** ADR-0191 (delivered forms), ADR-0076 (plot frames as files)

## Context

ADR-0191 delivered six forms and left the other report types without one; those reports refused to run until a form
had been drawn. There were two plot frames, both with IEC paths.

## Decision

* **Table forms are data.** `content/forms.toml` holds 49 of them: report type, name and columns (title, property,
  width). `form_starter` builds the table; only forms that are no tables are built in code. A test checks that every
  report type has a form and that every column shows a property that exists.
* **Six plot frames:** A3 landscape (the default), A4 portrait, an ANSI B frame for NFPA, the title blocks of GOST
  2.104 form 1 on A3 and A4 (Russian captions) and a cover sheet.
* **The rules of ADR-0191 stay:** a report without a chosen form takes the delivered form of its type; files the user
  has are never overwritten.

## Consequences

* This replaces ADR-0191's "Not yet delivered".
* A new report type needs a line in `content/forms.toml` before the tests pass.
* The GOST frames keep the program's 10 mm margin on all sides, not the 20 mm binding margin and 5 mm of GOST 2.104:
  a frame has one margin. The columns of the title block for changes and signatures are printed empty.
