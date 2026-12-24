# ADR-0175: Configurator discipline structure and schematic generation

**Status:** accepted (2026-11-24) · **Spec:** ECC-001, ECC-010, ECC-011, ECC-012, ECC-013, ECM-044 (T11.5) ·
**Builds on:** ADR-0173 (component model), ADR-0174 (formulas), ADR-0086 (macros), ADR-0088 (placeholder objects),
ADR-0101 (engine library)

## Context

A configured project must become a Seized Schematic project (ECC-001). Discipline components do not hold schematic
content. They reference resources:

* a wiring diagram references a project template;
* a page references a page macro;
* a fragment references a window macro (ECC-011).

Their parameters fill the macros' placeholders. Fragments are placed with a plug/socket mechanism (ECC-012,
ECM-044):

* A page macro holds free texts `#<Socket:Name>`, and a window macro holds one free text `#<Plug:Name>`.
* A component's parameter of type Socket or Plug, named after the token, gives the identifier.
* A fragment whose plug value equals a socket value goes onto that page, at that socket.
* Several fragments on one socket are placed in the order of a sort parameter.

Documents are never edited after generation. The model is changed and the project generated again (ECC-010).

## Decision

* **Discipline components are classes deriving from the schematic system types.** A component is one of:
  * a wiring diagram, deriving from `System.Schematic.SchematicDiscipline`;
  * a page, deriving from `System.Schematic.PageMacro`;
  * a fragment, deriving from `System.Schematic.WindowMacro`.

  Its resource is a file path on its class (`config_class.resource`), inherited like everything else. Path
  variables are expanded when generating. `Plug` and `Socket` are parameter types whose values are identifiers
  (text).
* **The discipline structure is computed, not stored.** It is derived from the project's enabled structure
  (disablers apply, ADR-0174) on each generation:
  * pages in structure order;
  * for each socket of a page, the fragments plugged into it.

  Fragments are resolved in two passes:
  1. A plug matches a page whose Socket parameter has the plug's value.
  2. Failing that, a plug matches a page named after the value. This is ECC-012's default order of the two
     strategies.

  When several pages match, the one sharing the deepest ancestor with the fragment wins, so the level hierarchy
  is respected. Fragments on a socket are ordered by their sort parameter, then by name. The parameter's name is a
  user setting (`SortOrder` by default, ECC-012).

  Keeping the structure computed means it can never go stale against the mechatronic structure it comes from.
  Being able to edit it by hand would contradict ECC-010.
* **Generation runs in the engine (ADR-0101) and makes a new project.**
  * **The project.** It is created from the wiring diagram's template (a basic project). Without a wiring
    diagram, an empty project is created.
  * **Pages.** Each page component's page macro is inserted, replacing pages of the same name. Every placeholder
    object on the inserted pages is assigned the component's evaluated parameters by variable name (ADR-0088,
    `assign_values`).
  * **Fragments.** For each fragment, the socket text on its page is found by the socket parameter's name. The
    window macro is placed so its plug text lands on the socket text.
  * **Several fragments on one socket.** Each one after the first is shifted along X by the widths of those before
    it, so their current paths sit side by side.
  * **Placeholders and anchors.** The fragment's placeholder objects take its parameters. The socket and plug texts
    are construction aids, removed once all fragments are placed.
  * **Problems.** A fragment with no matching socket, a missing resource, or a formula error is a generation
    message. It does not stop the rest of the project, as with formulas.
* **Generating again builds a new project.** The target project must not exist. Changing a parameter and
  generating again gives a second, consistent project, and the first is left as it was (ECC-010: generated files
  are never edited). Replacing a generated project in place, and recording each page's source component, come
  with the update commands of later tasks.

## Alternatives considered

* **A stored discipline structure that generation updates.** It would let the user rearrange it by hand, which the
  spec discourages. It would also need its own synchronization with the mechatronic structure.
* **Placing fragments by the macro handle instead of the plug text.** That ignores ECM-044, where alignment depends
  on the positions of the extension points only.
* **Writing the project directly, without the engine.** That would duplicate what macro insertion and placeholder
  assignment already do, including their numbering and master data rules.

## Amendment: generation commands (T11.34, 2026-11-30)

* **One target per project.** A configurator project's schematic is generated into
  `<model folder>/output/<project>/Schematic`, named by the schematic's instance-name parameter (ADR-0192) or
  after the project. The commands `config.generate_structure`, `generate_project`, `generate_code`,
  `generate_pages`, `update_pages`, `generate_and_open`, `generate_and_open_pages` and `open_schematic` work on
  that target; they take a project (or a component of it) or components by absolute name, a fragment standing
  for its page.
* **Generated pages are marked** with their component's absolute name (`configurator_component`). Later runs
  delete and regenerate only marked pages, so pages drawn by hand stay.
* **Reuse.** With the reuse preference an existing schematic is kept and only the generated pages of the listed
  components (all, for a whole generation) are replaced; without it the schematic is made afresh with only the
  listed pages. "Generate and open" always starts afresh (only the component's page), "generate and open pages"
  always keeps (the listed pages replaced).
* **Pages get free names.** Each page macro is pasted under the next free page name, so several pages from one
  page macro are several pages; before, a second one replaced the first.
* **The post-generation script** is a Rhai script (ADR-0093) whose `@start` function takes its arguments by
  name from the schematic's script-arguments parameter (a map or a list of pairs); whole numbers arrive as
  Integers; `refreshFS` is the configurator's own and passed to no parameter. A failing script is a message of
  the generation, not its failure.

## Amendment 2026-12-24: fragments on fragments, regeneration, the program's own options (T14.26)

* **Fragments take fragments.** A fragment's macro may hold socket texts too. What is plugged into it is placed
  relative to it, and its width counts with everything on it. A fragment never plugs into itself or into what hangs
  on it.
* **Fragments connect by where they lie**: autoconnect lines are derived from the placed points (ADR-0037), so a
  generation has nothing to do for them.
* **A page may be a window or symbol macro**: it is placed on a new page where it was drawn.
* **Page numbers.** The page number parameter names a page; a chapter's number is that of its first page, and its
  other pages follow. Regenerating a page puts it back at its number. A number that a page drawn by hand has is reported
  and not taken.
* **Macros choose by parameter**: the variant (letters, numbers or either), the representation type (its names are a
  model variable) and, for a placeholder named `#<Name>`, the value set. A value set or variant the macro lacks ends
  the generation before anything changed.
* **Reuse checks the template.** The schematic records a digest of the template it was made from. When the template
  changed, regenerating single pages is refused with that reason, and generating everything starts afresh.
* **Preferences** keep plug and socket texts, macro boxes and placeholder objects or remove them, make each fragment a
  group, and say whether the generation stops at the first fault.
* **What the spec says about an external CAD program** (restarting its engine after a number of runs, its background
  interface) has no counterpart: the generation runs in this program.
