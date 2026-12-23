# ADR-0170: External report processing

**Status:** accepted (2026-11-24) · **Spec:** HDOC-051, HDOC-052 (T10.83) · **Builds on:** ADR-0159 (harness
reports), ADR-0083 (spreadsheet templates)

## Context

HDOC-051 wants a harness report handed to a program the user chooses. The application writes the report's data
to a temporary XML file and runs the program with the XML path, the chosen output path and any extra arguments
the user configured for that report type. A sample processor ships with the application and fills one
spreadsheet template per report type. HDOC-052 wants a documented set of keywords for each of the eleven report
types: the names a processor finds the values under.

The report's own XML export (HDOC-058) has only the columns the report shows, and only under their registry
keys. A processor wants every value of the row, whatever columns the user chose to show.

## Decision

* **The keyword set of a report type is its column registry plus two prefixed families.**
  * Every column of the type's registry (ADR-0159) is a keyword under its key, whether the report shows the
    column or not.
  * Each free property of the part a row's object uses is a keyword `userdef_<name>`.
  * Each property of that part's master data is a keyword `master_<property key>`.
  * In both families, characters an XML name cannot hold become `_xHHHH_` (a space is `_x0020_`), as spreadsheet
    applications write them. A processor's template can then spell the keyword as the XML holds it.
  * `docs/report-keywords.md` lists the sets. It is generated from the registry, and a test fails when the two
    differ (`SEIZED_BLESS=1` rewrites it), so the documentation cannot drift.
* **The processing XML is a document of its own, not the HDOC-058 export.** Its root is `report`, with
  attributes for the type, the report's name, the project's name and the export date and time. It holds one
  `row` per report row with its kind, then one child element per keyword the row has. The date and time come
  from the application's clock, not the processor's, so a processor's output is reproducible from the XML alone.
* **The program runs without a shell.**
  * The program path and its extra arguments come from two settings per report type in the user layer, under
    Harness projects. They are never project or company settings, so opening someone's project cannot choose
    what runs on your computer.
  * The extra arguments are split on white space, with double quotes grouping. Path variables are expanded
    in the program path, as for external editing.
  * The program is started directly with the argument vector: XML path, output path, then the extra arguments.
    No command line is ever built from text.
  * The application waits for the program. A non-zero exit fails the export with the program's error output.
    The temporary XML is deleted afterwards either way.
* **The sample processor is a second binary of the command-line crate, `seized-report-xlsx`.**
  * It takes `<xml> <output> <template directory>` and fills `<directory>/<type>.xlsx`.
  * The filling lives in `seized-io` (`workbook_template::fill_report`), next to the labeling templates it
    shares its cell handling with. The binary is a thin, readable example of the protocol: the source developers
    are handed.
  * In a template, `$project$`, `$date$` and `$time$` are replaced wherever they stand.
  * One row holds a cell `START` and a cell `END`: they mark the first and last data columns. The row below them
    is the data row. Its cells between those columns hold `$keyword$` placeholders, and it is repeated once per
    report row. The marker row is cleared, and rows below the data row move down to make room.
  * An unknown keyword fills as empty text.

## Alternatives considered

* **Hand the processor the HDOC-058 XML.** It carries only the shown columns, so a template would break whenever
  the user hides a column in the report.
* **A shell command line per report type.** It is easier to type, but quoting differs between platforms and it
  invites injection through file names. An argument vector has neither problem.
* **A processor library loaded into the application (like plug-ins, ADR-0094).** HDOC-051 asks for any program,
  in any language. A separate process also keeps a crashing processor from taking the application down with it.
