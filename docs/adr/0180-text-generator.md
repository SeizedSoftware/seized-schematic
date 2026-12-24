# ADR-0180: The text generator

**Status:** accepted (2026-11-30) · **Spec:** ECF-043 (T11.27); ECM-035 to ECM-038, ECM-018, ECC-014, ECT-019 to
ECT-021, ECU-087 (T11.28) ·
**Builds on:** ADR-0174 (formulas), ADR-0175 (disciplines generated from the mechatronic structure)

## Context

Text documents and PLC sources are generated from templates. A template is ordinary text with embedded elements:
formulas, conditions and loops in `(*{ … }*)`, comments in `(*[ … ]*)`. The `(* … *)` brackets are the comment
brackets of IEC 61131-3 Structured Text, so a template is itself valid PLC source and keeps its layout in an
editor.

The same template is run for many components (every station of a plant, every row of a table), so reading it
once matters more than any single run.

## Decision

* **Compiled once, run per component.** `config_text::compile` turns a template into a tree of text, formula, IF
  and LOOP nodes; `Template::render(ctx, this)` runs it with a formula context and the component the text is for.
  The text discipline (T11.28) keeps the compiled template per resource and recompiles when the file changes.
* **Formulas are the formula language** (`config_formula`), parsed at compile time, so a syntax error is reported
  with its line before anything runs. They are evaluated with the application's context: the host, the formula
  cache and the variables a job gives.
* **Elements leave nothing behind.** An element is replaced by its result, and nothing else is added or removed:
  no line break, no indentation. The template's layout is the output's layout, as the spec says.
* **A formula's result as text:** a component is its name, null is nothing, anything else is written as the
  workbench shows it.
* **IF** takes a Boolean; null counts as false (a parameter not set). Any other type is an error, not a truthy
  value. `ELSE` is optional; `END_IF` closes, and `ENDIF` is accepted as the spec's prose spells it.
* **LOOP** runs over a list, set or bag; null runs no times. Without an index variable each element must be a
  component and becomes `this`; with one (`LOOP:x|list`) the element is bound to `x` and `this` stays. A bar
  inside the list formula (`select(x|…)`) is a block's, not an index variable: the variable is a plain name.
* **Comments** are dropped when the template is compiled.
* **Errors name the line**: an element not closed, an IF or LOOP without its END, an ELSE or END without its
  opening element.

## Consequences

* Templates are checked when compiled; the text discipline can report every broken template of a model without
  generating anything.
* Generated code depends only on the model and the template; the same model gives the same text.
* Replace parameters and the parameter sequences of the text discipline (`#{Type:Name=Default}`) are not part of
  the template language; they belong to the text discipline's parser configuration (below).
* A LOOP without an index variable over numbers or texts is an error rather than an implicit `this` that is not
  a component: formulas could not tell what `name` or `$Speed` would mean on a number.

## Text disciplines (T11.28)

* **A text discipline is library objects** (`config_text_discipline`), made in one step with everything named
  after it: the configuration (`Report`), its parser configuration (`ReportParser`), the abstract top-level class
  every component of the discipline derives from (`ReportComponent`, a `System.Text.TextModule`), the root class
  (`ReportRoot`, a `System.Text.TextDiscipline`) and three sequence actions (generate structure, generate code,
  both and open). The library must import the `Text` system library.
* **The spec's per-discipline commands are generic.** One command each, `textdiscipline.generate_structure`,
  `generate_code`, `open_internal` and `open_os`, takes the project and the discipline; the actions call them
  with their names. A command per discipline would put code into the model. Configurator commands are the
  actions whose ids start with `config.` or `textdiscipline.` (`config_action::is_command`).
* **The actions apply to every mechatronic component**: an action may name a system type as its class.
* **Levels as in the mechatronic structure.** A class's level is the nearest of itself and its superclasses
  deriving from the top-level class; a level permits the levels below it (Body > Chapter > Line).
* **The discipline structure is computed, not stored.** Its components stay where they are installed in the
  configuration; generating arranges them: below the component whose socket the plug value names (or, with
  "names define sockets", one of that name), else below the nearest component whose level may hold it, the
  first in order among equally near ones. Siblings follow the sort parameter, then the configuration's order.
  Templates navigate this structure: while a discipline generates, `dos`, `dc`, `droot` and `rdos` follow it.
  Nothing generated is written into the model, so the model never holds a stale copy; as for the schematic
  (ADR-0175) the structure is derived each time.
* **Output types**: a folder (named after the component, its children inside), a file (its resource copied), a
  template file (named after the component with its resource's extension, the resource expanded) or a fragment
  (expanded where a template asks for `content` of it). The output is written into
  `<model folder>/output/<project>/<discipline>`, emptied first so nothing obsolete stays.
* **Parameter sequences** (`#{Type:Name=Default//Comment}`, tokens from the parser configuration) are replaced by
  the component's parameter values after its template ran. Assigning or changing a class's resource and saving
  creates the parameters it names and the class lacks, on the class itself.

## Amendment 2026-12-24: one file, links, names and the shown structure (T14.26)

* **The structure is shown** below the project catalog when it was generated, and leads to and from the project's
  components. It is a view of the last generation, still not stored in the model. `derived` and `origin` follow it.
* **A discipline can write one file** named after it, holding the contents of all resources in the structure's order.
* **Links.** `link()` in a template gives the way from the file it stands in to the file of a component.
* **Names of folders and files** come from a name parameter, which may hold a formula.
* **Resources may be internal**, as for the schematic.
* **Parameters can be made in a parameter unit** instead of on the class, so that several classes share them.
