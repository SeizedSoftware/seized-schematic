# ADR-0005: Settings layers, stores and schemes

**Status:** accepted (2026-11-04) · **Spec:** UI-041…045, UI-055, SYS-006, SYS-009

## Decision
* Four layers, each with its own store (UI-055). A setting belongs to exactly one layer; there is no implicit cascade.
  * **Company** (`<config>/openplan/company/<company>.toml`, company = env/OS-derived name, fallback `Basic`)
  * **Station** (`<config>/openplan/station/<hostname>.toml`)
  * **User** (`<config>/openplan/user/<os-user>.toml`)
  * **Project** (`settings` table in the project database)
  `<config>` = OS config dir (`directories` crate), overridable by a configured shared directory.
* A `SettingsRegistry` declares every setting: path (`user.gui.language`), layer, type, default, description.
  Values not present in a store resolve to the registry default. "Reset to defaults" (UI-043) deletes entries.
* **Schemes** (UI-041): named presets of a settings group (e.g. a PDF export scheme). Stored as sub-tables of the owning
  layer, exportable/importable as standalone TOML files.
* Export/import of whole layers (UI-044) uses the same TOML format.

## Consequences
* Settings are human-readable and diffable. Unicode user, host and path names are supported (SYS-009).
