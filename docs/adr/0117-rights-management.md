# ADR-0117: Rights management

**Status:** accepted (2026-11-19) · **Spec:** PART-040…043, NEWS-021, UI-045 (rights) · **Builds on:** ADR-0092
(action registry), ADR-0095 (multi-user locks, which already give UI-045's exclusive settings access)

## Context

Rights management decides who may do what: which commands run, which dialogs edit, which API actions the command
line and scripts reach. Users sign in by their operating-system name or a cloud account. Administrators collect
users into *permission groups*. A user's rights are the union of the rights of every group they belong to, directly
or through a team or directory group. The rights live in one central, obscured database. The program needs that
database to start, even when rights management is off.

What exists:

* every command is an action in the `ActionRegistry` (ADR-0092), with an enable predicate, and the command line and
  scripts run actions through `execute_via(channel, …)`;
* `AppState::can_edit` is the predicate of every editing action, and edits are refused through it;
* the settings dialog lists settings pages by category;
* startup runs fatal environment checks (`session::self_check`) before the program becomes usable;
* the project lock (ADR-0095) already keeps a second user from changing project settings (UI-045).

## Decision

### The model (`seized_core::rights`)

* **Operating mode:** without rights management (the default: everyone is an administrator), sign-in with a cloud
  account, or sign-in with the operating-system user name.
* **Principals.** A cloud user or team, or an operating-system user or directory group: a name (the e-mail or
  `DOMAIN\name`), a description, the team a cloud user was imported with, the members of a team or group, and the
  permission groups assigned. A user's groups are their own, plus those of every team or directory group they are
  a member of.
* **Permission groups:** a name (case-sensitive), a description and a set of rights.
  * *Administrators* holds every right. *Guests* holds every command and dialog right except editing project and
    master data, so a guest can look but not change anything. Neither can be edited or deleted, and their rights are
    computed, not stored, so new rights of later versions reach them.
  * *Master data editors* and *Schematic editors* are editable examples, filled when the database is created.
  * A group assigned to anyone cannot be deleted.
* **Rights.** A right is a string id, in one of three kinds, grouped by topic (the action's area: `page`, `edit`,
  `insert`, …):
  * `cmd:<action>` for each command;
  * `api:<action>` for each action offered on the command line or to scripts;
  * `dialog:settings.<category>` for each settings page.

  Named rights complete the tree:
  * `project.edit`: change project data (the right `can_edit` requires);
  * `master_data.edit`;
  * `master_data.generate_preview_images`;
  * `parts.configure_property_write_protection`;
  * `parts.configure_user_defined_properties` (NEWS-021: the former "configure properties");
  * `project.delete_reference_projects`.

  A few actions require a named right instead of their own command right (a fixed table): for example,
  `data.user_properties` requires `parts.configure_user_defined_properties`.
* **Effective rights** are computed once at sign-in from the database, the signed-in user name and their directory
  groups, as either *all* or a set.

### Enforcement

* **Actions.** The registry gets one guard: `set_guard(fn(&S, &ActionDef, Option<Channel>) -> bool)`.
  * `is_enabled` consults it, so a denied command is shown disabled.
  * `execute` refuses a denied action as `Disabled`, the same as any disabled action, rather than failing in its
    handler.
  * `execute_via` passes the channel, so the command line and scripts need the `api:` right.
* **Editing.** `can_edit` also requires `project.edit`, which makes a guest read-only everywhere edits are checked.
* **Settings (UI-045).** Settings pages whose `dialog:` right is missing are not listed. Exclusive access to project
  settings is ADR-0095's project lock, unchanged.

### The database (`seized_store::rights_store`)

* A separate SQLite file. Its location is a station setting, `station.rights_database`, by default
  `$(STATION_CONFIG)/rights.srdb`.
* One table holds the model as JSON, obscured by a fixed XOR key stream. It is not human readable, but it is not
  encrypted either. Protection is the operating system's file permissions, as the spec says.
* A write-protected file loads. Saving it is refused with a message, and the dialog title says it is write-protected.
* **Installation and start.** The first start of a station (its configuration has no installation marker) creates
  the default database and the marker. Afterwards a missing or unreadable database is a fatal startup check, so the
  program refuses to start.
* **Legacy import (NEWS-021).** Format 1 databases had a local sign-in mode with local users and passwords. Importing
  one maps that mode to "without rights management" and drops the local users. The groups are kept.

### The dialog

*Rights management* (File › Settings area) shows:

* the operating mode;
* the *Users* folder: import an operating-system user or group by name, edit its description, delete it;
* *Permission groups*: new, copy, edit, delete;
* for the selected group, the rights tree with tri-state topic boxes and a find field, and the users assigned to
  the group;
* for the selected user, the groups as check boxes.

OK saves to the database. The signed-in name shows in the dialog's header and in the user settings' display page.

## Consequences

* The cloud directory has no counterpart here: cloud users and teams cannot be imported, so the cloud sign-in
  mode can only be chosen. This is a KNOWN-GAPS row, and so is the operating system's user picker (names are
  typed).
* Revoked commands are disabled, not hidden. Commands reachable elsewhere behave the same.
* Concurrent administration keeps the last saver's changes, as the spec says.
