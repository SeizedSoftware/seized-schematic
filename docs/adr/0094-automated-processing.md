# ADR-0094: Automated processing

**Status:** accepted (2026-11-18) · **Spec:** AUTO-001…006, PRJ-021 *(rest)* (T6.32) · **Builds on:** ADR-0005
(schemes), ADR-0092 (actions), ADR-0093 (scripting) · **Needed by:** T6.39 (further automated actions)

## Context

Automated processing runs a user-defined sequence of project actions over the current project, over the pages
selected in it, or over several projects chosen in project management (AUTO-005, AUTO-006). Users compose the
sequence in a dialog without writing code (AUTO-003, AUTO-004), and each sequence is saved as a scheme that also
produces a script file in the company scripts directory (AUTO-001). AUTO-002 lists the actions that may be chosen,
each with its settings dialog.

What the code offers:

* every operation AUTO-002 names that Seized Schematic has is already a registry action (ADR-0092): `compress`,
  `backup`, `export`, `print`, `reports`, `label`, `check`, `generate`, `translate`, `partslist`, `synchronize`,
  `projectmanagement`. Each declares its parameters with descriptions and allowed values;
* actions that export or check take a page type and a project type (`PDFPAGESSCHEME` / `PDFPROJECTSCHEME`,
  `TYPE:PAGES` / `TYPE:PROJECT`, …). A page type without named pages covers the pages selected in the page
  navigator, so the selection reaches an action without being passed to it;
* schemes (ADR-0005) are named, user-specific value maps with New, Save, Copy, Delete, Export and Import;
* scripts (ADR-0093) call actions with `execute(name, #{…})`, and `ExecuteScript` binds its parameters to the start
  function.

## Decision

* **A scheme is a list of steps.** The schemes live in the scheme group `automation.schemes`. The value `steps`
  holds the steps as JSON text: each step has a catalogue entry, a description and the parameters its settings
  dialog set. JSON in a text value goes through scheme export and import unchanged, and the order of the list is
  the execution order.
* **The catalogue maps AUTO-002 onto actions.** Each entry (`seized_core::automated::CATALOGUE`) has:
  * a stable key and a label;
  * the action it runs;
  * the parameters it fixes, for example `TYPE:DELETESTOREDPROPERTIES`;
  * optionally a scope parameter, with its project value and its selection value (`TYPE` = `PDFPROJECTSCHEME` or
    `PDFPAGESSCHEME`);
  * the parameters its settings dialog offers.

  The settings dialog is generated from the registry's parameter definitions:
  * a parameter with the values `0` and `1` becomes a checkbox;
  * other parameters with allowed values become drop-downs;
  * everything else becomes a text field.

  An entry without offered parameters has no dialog (AUTO-003). The AUTO-002 entries Seized Schematic has nothing
  for are left out of the catalogue and recorded in KNOWN-GAPS: model views, Komax, NC, Perforex, RiPanel,
  topology and routing.
* **Saving writes the script.** Save writes `<scheme name>.rhai` to the scripts directory, the company setting
  `company.scripts_dir` (default `$(COMPANY_CONFIG)/scripts`), and so does every change made through the Settings
  dialog. The script has one `@start fn run(entire)`, which `execute`s the steps in order and picks each scope
  value from `entire`. `ExecuteScript /ScriptFile:… /Param1:1` therefore runs a scheme from the command line or
  from another script.
* **Running executes the steps, not the script.** The run dialog and project management resolve the steps
  themselves and call `run_action` through the script channel. This is the same path the script takes, without
  the script thread and the file. A scheme whose script was deleted or edited by hand still runs as it is shown
  in the dialog. The generated file is regenerated on the next Save, so hand edits do not survive; that is stated
  in its header.
* **Errors do not stop the sequence.** A failing step writes a system message (module Automated processing),
  naming the project, the step's row and the error, and the next step runs. The steps are independent: a
  failed check must not keep the backup after it from being made. The run reports how many steps failed.
* **Several projects run one after another with the project scope.** Each project is made current with
  `resolve_project`, the steps run with `entire` set, and the project is closed again if the run opened it.
  Projects already open stay open.
* **Project import (NEWS-022).** The entry *Import project* and the shipped scheme *Project import* bring projects of an
  older version to the current one. The step runs before the project is opened, because an older one does not open. Each
  project is first backed up into its directory as `<name>.schema<n>.sschbak`, an archive of the unchanged old database
  that this version can restore and import again.

## Consequences

* Adding an automated action means adding a registry action and one catalogue entry; the dialog and the script
  come with it.
* Steps refer to catalogue keys, not to action ids, so an action can be renamed without breaking stored schemes.
* The script is a by-product. Users who want to edit the logic copy the script under another name and run that
  with `ExecuteScript`.
