# ADR-0098: Working sections and subprojects

**Status:** accepted (2026-11-18) · **Spec:** PRJ-076…081, PDAT-040, DEV-062 *(rest)*, EDT-011 *(rest)*, AUTO-023
*(rest)*, API-049 *(rest)* (T6.37) · **Amended by:** ADR-0260 (what a section takes in, whole-project commands, storing back) · **Builds on:** ADR-0034 (change protection), ADR-0090 (revisions),
ADR-0095 (multi-user)

## Context

A large project is divided into working sections, each described by a filter scheme of structure identifiers and
trades with wildcards (PRJ-076). A user chooses a section. The navigators then show its pages, and editing is
limited to it until the user temporarily extends work to the whole project. An administrator assigns editors
(PRJ-077, PRJ-078). Sections that do not overlap become subprojects (PRJ-079):

* **Filing off** copies a section into a project of its own, `<project>#003`. The original section is protected,
  and references to objects outside the section are kept as external cross-references (PRJ-080).
* **Storing back** replaces the original section with the edited pages and removes the protection (PRJ-081).
* Sections are revised independently (PDAT-040).

What exists:

* Page filter schemes test structure identifiers, the trade and placed functions, with `*` and `?` wildcards.
  `AppState::page_visible` is where every navigator asks whether a page shows.
* Change protection has the sources `Subproject` and `WorkingSection` (ADR-0034). The session refuses changes to
  protected objects (`protection::guard`).
* Completing pages under revision control protects them and sets an index (ADR-0090).
* Object ids are UUIDs that survive a copy of the database.

## Decision

* **A working section is a page filter scheme listed in the project.** The project setting
  `project.working_sections` holds the list as TOML. Each section has:
  * its scheme name and description;
  * its editors, as upper-case sign-in names;
  * a lock: the number of the subproject it is filed off to;
  * the subproject's directory, and its "only extend" flag.

  A section's pages are those its filter lets through. Pages of the general trade pass a filter on the trade
  regardless (PRJ-077): the trade criteria are left out when testing them. Two sections **overlap** when they
  share a page.
* **Choosing and activating.**
  * A user chooses sections by being one of their editors (the "My defined working section" column).
  * Administrators edit the editors of every section. Rights management comes in Phase 7, so the administrator
    dialog is open to every user, and its editors are typed.
  * The project setting `project.working_sections.active` turns sections on. A project with sections on opens
    with the dialog (PRJ-076).
  * "Work temporarily in entire project" is a session flag; it is not stored.
* **Scope.** With sections on, a user who chose some, and the session flag off:
  * The session holds the set of pages in scope. `page_visible` hides pages outside it, so every navigator and page
    list follows.
  * User edits of objects on pages outside the scope are refused by a guard next to the protection guard, with the
    message "outside your working section". Derived changes, such as connection updates, are not refused.
  * Objects on no page (unplaced functions, project data) stay editable.
  * The navigator title shows `%` before the project name.
* **Revisioning a section (PDAT-040).** "Complete working section" completes exactly the section's pages
  (ADR-0090) and adds the `WorkingSection` protection source. The other sections stay editable.
* **Filing off (PRJ-080).**
  * Filing off needs the project open exclusively, as PRJ-079 asks; the dialog reopens it so.
  * Only sections that overlap no section already filed off can be filed off.
  * The project database is copied to `<dir>/<project>#NNN`. The number is the next free one, three digits.
  * In the copy, every page outside the section is deleted with everything on it. Its section list is cleared and
    the project property "subproject of" is set to the original's file and number.
  * Functions and interruption points in the copy whose counterparts went with the deleted pages get the external
    cross-reference property and the `Subproject` protection source. The counterparts are matched by device tag,
    and for interruption points by name. The value lists the counterparts' pages, prefixed by the project setting's
    prefix.
  * With "only extend", the copy's remaining objects are protected too.
  * In the original, the section's pages and everything on them get the `Subproject` protection source, and the
    section is locked with the number.
* **Storing back (PRJ-081).**
  * Every object on the section's pages in the original is deleted.
  * Every object on the subproject's pages is inserted with its id, with its external cross-references and the
    subproject's protection sources removed.
  * The section is unlocked, and the subproject's files go to the system's trash.
  * Pages of the subproject outside its section stop the store unless the user confirms.
  * **Update** stores without deleting the subproject, which stays filed off.
* **Sub-subprojects** use the same mechanism. Their numbers append `#NNN` to the subproject's name.
* **Actions.** `subprojects /TYPE:FILEOFF|STORE /PROJECTNAME /SPNR /DESTINATIONPATH /EXPANDONLY` (AUTO-023,
  API-049).

## Consequences

* Whole-project operations, such as numbering or report generation, still see the whole project. Only navigators
  and edits follow the section, and KNOWN-GAPS records this.
* A subproject is an ordinary project: it can be opened, edited, backed up and sent out. Its link to the original
  is only the "subproject of" property and the original's section list. Renaming or moving either breaks it, as
  PRJ-079 warns.
* Storing back relies on object ids. Objects created in the subproject keep their new ids in the original.
