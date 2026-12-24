# ADR-0297: Generator libraries are written in the window

**Status:** accepted (2026-12-24) · **Spec:** BLD-001, BLD-007…026 (T14.28) · **Amends:** ADR-0210, ADR-0211, ADR-0212

## Context

The project generator evaluated rules completely, but a typical's variables, rules and elements could be written only by
scripts. Instances worked on the first level only, ladder numbers were evaluated and then dropped, and command-line
generation reached only projects on the same computer.

## Decision

* **Each change is stored at once** in the editing version, as everywhere else in the program. Users generate from
  published versions, so an unfinished typical reaches nobody.
* **The window edits copies with the functions scripts use.** What reaches beyond one typical, such as renaming a
  variable, is one function of the core: it renames the variable in every formula, group and configurator that reads it.
  Comments and texts in quotes stay as they are.
* **A formula is checked where it is typed.** The error stands below the field. A formula with an error can be stored,
  because the other half of a change is often in another field; generation refuses it. A variable's visibility is the
  exception: it may read only the variables before it, which is checked when it is entered.
* **An instance is addressed by its path** (`Spot`): the element of the configurator, the instance, and so on inside it.
  Answers, files and the questionnaire use the same path, so a cabinet with racks with modules works at every level.
  In files a nested block is written inside its instance (XML), or as `Rack#2/Module` (XLSX).
* **A ladder number is a numbered line of the page's plot frame.** A window macro with one is moved to the middle of that
  line. When the frame has no such line, the run ends with a message.
* **Mounting clearances** of a part widen its place on the rail when the typical says so.
* **Command-line generation into data management** (`--storage`, `--server`) fetches the project, generates and stores it
  again. A run that fails stores nothing. The token comes from `--token` or `SEIZED_TOKEN`.

## Decided against the wording of the specification

* **Import of legacy configurator libraries (BLD-006).** Their format is not documented and no file is available, so
  there is nothing to build against or to test with.

## Alternatives considered

* **A Save button.** It protects nothing that publishing does not, and adds a way to lose work.
* **Refuse to store a formula with an error.** Two fields that depend on each other could not be changed one by one.

## Consequences

* Two designers who edit the same typical at the same time overwrite each other's last change; a library is one file.
* Generation in a browser belongs to the browser pages (T14.31).
