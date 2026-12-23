# ADR-0085: Master data management

**Status:** accepted (2026-11-14) · **Spec:** EDT-058, MD-001, MD-002, MD-003, MD-007, MD-009, PRJ-039, PRJ-047, PRJ-050, PRJ-052, RPT-020 (the per-form Synchronize
flag) · **Builds on:** ADR-0029 (symbol libraries), ADR-0066 (forms), ADR-0076 (plot frames), ADR-0084 (system
message log)

## Context

A project keeps its own copies of the master data it uses, so it never links live to the pool:
* symbol libraries are `symbol_library` objects with their symbols;
* forms are `form` objects, and plot frames are `plot_frame` objects, each holding its file's text.

The pool is the user's folders: one directory per symbol library, plus `.sschform` and `.sschframe` files.

Before T5.33, each category handled its own copying:
* Symbol libraries could be updated from their files, and only those (DEV-021, MD-013).
* Report generation copied forms over the project copy without comparing them.
* Plot frames were copied once, on first use.

None of the copies recorded a date, so nothing could tell which side was newer. MD-009 and PRJ-039 ask for more:
* Complete, Update and a two-way synchronization.
* A status per item: newer, identical, not stored.
* A warning before newer data is replaced by older.
* Names compared case-insensitively.

## Decision

* **One model, `seized_core::master_data`.**
  * An item is its data (`Data::Library`, `Data::Form`, `Data::PlotFrame`) plus an optional modification date
    (seconds since 1970).
  * Items are identified by category and lower-cased name.
  * Two items are identical when their content is identical, ignoring the name's case. For libraries, the content
    is the symbols' text.
  * When they differ, the dates decide the status: project newer or system newer. A copy without a date counts as
    older than a dated file. Without dates on either side the status is "different".
  * `compare` produces the rows of both lists, and `Filter` gives the PRJ-039 filters.
* **Dates.**
  * Project copies carry `master_data_modified` (internal).
  * `master_data::store` writes a pool item into the project, either as a new copy or replacing the copy of that
    name in any case, and gives the copy the item's date.
  * A library already in the project only takes graphics that fit (`project_symbols::update_graphics`). Any
    incompatibility refuses the item with its messages (MD-009: the update stops).
  * Plot frames adopted on first use, and forms copied by report generation or Output to pages, go through the same
    path when they come from the pool, so they are dated too.
* **The pool on disk, `seized_store::master_data_store::Folders`.**
  * Items are read from the user's folders, dated by their files' modification times. A library takes its newest
    file's time.
  * Items are written back with the item's date set as the files' modification time. A copy taken over in either
    direction then compares as identical and keeps its age.
  * Writing keeps the pool's spelling of the name and a library's own description and version.
* **References.** `master_data::referenced` collects the master data a project names:
  * from its objects: the symbol libraries of components, the forms of report blocks, the plot frames of pages;
  * from its settings: the standard plot frame and the forms of the output settings.

  `missing` lists the referenced items the project does not store. The special library and the built-in frames are
  never missing.
* **App (`master_data_ui`).**
  * Complete project, Update project, and the Synchronize project dialog: both lists, the filter, the arrow
    buttons, and the Update menu with Project and System. Replacing newer data with older asks first.
  * Results and pool items that cannot be read go to the system message log (module 5).
  * None of this runs while a symbol, form or plot frame editor is open.
* **Settings (MD-002).**
  * `project.master_data.synchronize_on_open` is the master switch. It replaces the symbol-only setting, which is
    removed.
  * On opening with the switch on, three kinds of item are updated from newer pool items:
    * the symbol libraries marked Synchronize;
    * the forms whose output settings are marked Synchronize (RPT-020);
    * with `project.master_data.synchronize_plot_frames`, the plot frames.

* **Directory schemes (MD-003).**
  * Directory schemes are user schemes of the group `user.directories`. Each stores the five folder settings
    (projects, basic projects, symbols, forms, plot frames). Default holds the installation's folders.
  * Choosing a scheme writes its folders into the settings, and `user.directories.scheme` names the scheme in use.
    The settings stay the one place the app reads its folders from.
  * The selector with its scheme toolbar sits on the Paths settings page and in both synchronization dialogs.
* **Shipped master data (MD-007).**
  * `master_data::shipped()` is the starter symbol library and the built-in plot frames, all dated
    `SHIPPED_DATE`, a constant raised whenever shipped data change.
  * The dialog compares the user's folders with the shipped data through the same `compare`: the user's items are
    the project side, the shipped items the system side. It offers the MD-007 filters and the Update menu (replace
    older, add extensions, both).
  * On the first start of a version, `user.master_data.shipped` is below `SHIPPED_DATE`:
    * missing items are copied;
    * if shipped items would overwrite the user's, the prompt asks Yes (synchronize automatically),
      User-defined (open the dialog) or No.

    Automatic runs (`/Auto`) ask nothing.

* **Backing up and restoring master data (PRJ-052, PRJ-047).**
  * `seized_store::master_data_backup` packs the chosen items of one category losslessly into an SQLite archive.
    The archive holds its files, with their modification dates, and an `info` table: category, description,
    creation time, items, and the sub-folder of the category's master data folder they came from.
  * Each category has its own extension: `.sschbsym`, `.sschbform`, `.sschbframe`, `.sschbbase`, `.sschbparts`,
    `.sschbuser`.
  * The categories are symbol libraries, forms, plot frames, basic projects, parts data and the user's settings.
    Dictionaries, macros and outlines have no pool yet.
  * Restore can write into the noted sub-folder. It asks before creating a missing folder or overwriting items,
    and it keeps entries inside the target folder.
  * A single restored project that differs from the pool opens Synchronize project with "Show differences"
    (PRJ-050).

* **What forms and plot frames carry (EDT-058, MD-046).**
  * Saving a form or plot frame from its editor stores the definitions of the user-defined properties its text
    names, as exchange XML. The editing project takes the real project's definitions, so they can be used there.
  * Taken into a project, the definitions the project lacks come along, unless
    `project.master_data.use_property_configurations` is off.
  * These definitions are left out of the content comparison.
  * Plot frames hold images as referenced files, refreshed wherever a page shows the frame.

## Consequences

* Dates exist only from T5.33 on. Older copies show as older than their files, and an Update brings them in line.
* The backup and restore of single categories (PRJ-052) builds on `Folders` and `compare`. Synchronizing on save and backup
  comes with the backup work.
