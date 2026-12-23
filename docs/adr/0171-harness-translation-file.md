# ADR-0171: Harness translation file

**Status:** accepted (2026-11-24) · **Spec:** HDOC-049, HDOC-063, HDOC-075 (T10.83) · **Builds on:** ADR-0159
(harness reports), ADR-0091 (dictionary)

## Context

HDOC-049 wants report and drawing texts in a second language, taken from a user-maintained translation file.
That file has one column per language and comes with a standalone editor. The application settings name the
file (HDOC-063). Each document switches user-defined translation on and picks its language (HDOC-075).
Translated are:

* in reports: the column headers and the Type column of the bill of materials;
* in drawings: table headers and titles.

The schematic module already has a dictionary (ADR-0091). It translates multilingual texts stored in the
project: a translation run writes the translations into the texts. The harness texts that HDOC-049 names are
not project data. They are the application's captions (column headers) and labels (item types).

## Decision

* **The translation file is CSV, UTF-8, with a header row of language names.** Each further row is one text in
  every language. Any spreadsheet application opens it (SYS-008), and it reads and writes through the core's
  CSV module. The first column is the language the application's own texts are written in.
* **A text is translated by looking it up, when it is shown.** The lookup matches the text against any column
  of a row and returns that row's cell in the document's language. An empty cell, or a text that is not found,
  stays as it is. Nothing is written into the project. Changing the file or the language changes the next
  display or export, and a project opened without the file shows the original texts.
* **The settings:**
  * The file is a user setting (`user.harness.translation_file`), like other per-workstation files.
  * Whether a document is translated, and into which language, are properties of the report or drawing document.
* **The translation reaches reports where they are presented.**
  * `harness_reports::header` and the row presentation (`display_rows`, for the Type column) take the loaded
    file.
  * The txt, csv and xlsx exports, the report window and the command line (`--translation <file>`) all pass it
    on.
  * The data stays untranslated: `rows`, the HDOC-058 XML and the processing XML of ADR-0170 carry keys and
    values, not captions.
* **The editor works on the file, not on the project.** It offers new, open, save and save as.
  * Add language takes a name and either leaves the cells empty or copies them from a language chosen in the
    editor.
  * Remove takes only languages added since the file was opened. It asks for confirmation first, so a file's
    own languages cannot be lost by a slip.

## Alternatives considered

* **The schematic dictionary (ADR-0091).** It is a database of terms per project or company with its own
  exchange formats. HDOC-049 asks for one file the user edits by hand, column per language.
* **Translating into the project at a run, as the dictionary does.** The texts in question are not stored in the
  project, so there is nothing there to translate.
