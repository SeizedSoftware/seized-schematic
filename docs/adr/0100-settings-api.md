# ADR-0100: The settings, property and selection API

**Status:** accepted (2026-11-17) · **Spec:** API-023…030, AUTO-047…049 (T6.25) · **Builds on:** ADR-0005 (settings
layers, stores and schemes), ADR-0092 (actions)

## Context

ADR-0005 gave settings four layers (company, station, user, project), one store each, and a registry that declares
every setting with a single value. Each layer is exported and imported as TOML. Phase 6 opens settings and
properties to scripts, the command line and add-ins. The spec asks for more than that model offers:

* **Indexed settings (API-025).** A setting can hold several values, indexed 0 to count−1 without gaps. Removing a
  value shifts the later ones down. Reading past the count is an error.
* **The exchange file (API-026).** Settings exports are XML with a documented structure: a `Settings` root with a
  format version; category elements (company, install, project, station, user); a module, then up to ten nested
  levels down to a leaf; typed leaves with one `value` per index; ranges; multilingual strings as
  `lang@text;` lists. Re-importing an export reproduces the settings exactly.
* **A settings API for code (API-027, API-028).** Code reads and writes values by path and index, counts values,
  reads defaults and expands path variables. It walks nodes (the settings and sub-nodes under a path prefix),
  creates settings of its own, and copies a node into a new one (merge). Project settings use the same operations,
  bound to a project and written without the `project.` prefix.
* **Actions (AUTO-047…049, API-024, API-029, API-030).** `SetSetting`, `SetProjectSetting`, `ExportSettings` and
  `ImportSettings` (with INSERT, OVERWRITE and UPDATE). `GetProperty`, `SetProperty` and their page and project
  variants. `selectionset` for the current project, selected projects, pages and layout spaces. Each has the
  channels AUTO-017's matrix gives it.

## Decision

* **Indexed settings live beside the single ones.** `SettingDef` gains `indexed: bool`.
  * Index 0 is stored under the setting's path; index n under `path[n]`.
  * `Settings::count`, `get_at`, `set_at` and `remove_at` work on any setting. A plain setting has count 1.
  * `get_at` past the count is `SettingError::Index`. `set_at` at the count appends, and further out is an
    error. `remove_at` shifts the later values down and drops the last key.
  * The TOML stores keep working: `path[n]` is a quoted key.
  * Existing settings that hold a list as text (numbering groups, identifier sets, …) are not migrated. Their
    values are structured documents, not the flat lists API-025 describes.
* **Settings created by code.** `Settings::add(path, declaration, mode)` declares a setting at run time in the
  user, station, company or project layer.
  * A `Declaration` has a kind (bool, int, double, string), a default as text, allowed values (strings), a range
    (ints) and whether the setting is indexed.
  * The declaration is stored as JSON in the layer's own store under the reserved node `<layer>.declared`
    (`user.declared.demo.test` defines `user.demo.test`). Loading a store declares its settings again before
    their values are read, and forgets those of the store loaded before. A reset keeps declarations.
  * `AddMode::Insert` leaves an existing run-time setting alone (API-027's creation flag). `AddMode::Overwrite`
    replaces its definition and drops the stored values it no longer accepts.
  * Run-time definitions are leaked into the registry's `&'static` strings. They live as long as the program, and
    scripts declare few. A redeclaration with an identical choice list reuses the leaked one.
  * A declared setting cannot shadow a built-in one, nor lie in the reserved node.
* **Nodes are path prefixes.** `Settings::node(prefix)` lists the settings and sub-nodes directly under a prefix,
  `node_settings(prefix)` every setting below it. A sub-node exists while a setting lies below it, so "created
  on demand" needs no storage.
  * `merge(from, to)` copies every value below one node to the same relative paths below another. Missing
    targets are declared like their sources: types that only carry text (paths, fonts, forms, …) become strings.
  * `default_of` and `expanded` (path variables expanded) complete API-027's settings object.
* **Project settings** are the project layer of the same `Settings`, holding the current project's store. Code
  names them without the `project.` prefix (`SetProjectSetting`, and the script API's project settings object in
  T6.27), and binding to a project means making it current first, as `SetProjectSetting`'s `Project` parameter
  does.
* **Schemes are read by group.** `AppState::scheme_group(group)` finds a scheme group the application holds and
  `SchemeSet::value(scheme, path, index)` reads a scheme's settings. A contract test keeps the list of groups in
  step with the state.
  * The active scheme is known for filter groups (their active filter). Other groups record the scheme in use in
    a setting of their own dialog, or not at all; their active scheme is a KNOWN-GAPS row.
* **The XML exchange file is an export format only.** The stores stay TOML (ADR-0005), and so does the UI-044
  export of a layer. The settings actions (`ExportSettings`, `ImportSettings`) and the API read and write the XML
  of API-026.
  * `seized-store::settings_xml` writes a `Settings` root with `version` and `product` attributes, then one
    element per category: `company`, `station`, `user`, `project` (`install` reads as station).
  * Within a category, the first path segment after the layer is the module and the rest are levels. A leaf is a
    `setting` element with `name`, `type` (bool, int, double, string, multilanguage string) and `value` children.
  * Text values with a choice list carry it as the `range` (`a/b/c`). Multilingual values are written
    `lang@text;`. Paths deeper than ten levels are refused.
  * The import reads the same structure back and applies one of INSERT (only settings without a value), UPDATE
    (values replaced) or OVERWRITE (values replaced, run-time definitions too).
  * `docs/settings-exchange.md` documents the format with the spec's three examples. A round-trip test checks that
    a re-import reproduces identical settings.
* **Properties by key or name.** The property actions take `PropertyId` (the property's registry key, e.g.
  `function_text`; this model has no property numbers) or `PropertyIdentName` (a user-defined property's
  identifying name), plus `PropertyIndex` and `PropertyValue`. Values are parsed and shown as the property grid does: the same
  `parse_value` and display format. Setting a property that does not exist fails and writes a system message
  (API-030). The get actions are offered to scripts only; the set actions to the command line, scripts and the
  ribbon (AUTO-017).
* **The selection set** reads the application state.
  * `AppState::selection_set()` (API-023) returns the current project, the selected pages and the objects
    selected in the focused panel.
  * With a page focused in the graphical editor, the pages are that page and the objects its selected elements.
    Otherwise the pages are the page navigator's selection, and the objects the focused navigator's selection.
  * `focused_tab` follows the dock's focus every frame for this.
  * `selectionset` (AUTO-048) writes the current project, the selected projects in project management, the
    selected pages or the layout spaces as AUTO-048 names them, joined by `;`. The layout spaces are those marked
    in the layout space navigator, else the one open in the 3D view (T14.3).
  * The property actions work on the same selection.

## Consequences

* T6.27's script API wraps these functions without more model work.
* An XML export is readable by people and by other tools. Internal storage keeps the diffable TOML of ADR-0005.
* Run-time settings make the registry growable. Code that iterates the registry must not assume it is fixed at
  start.
