# ADR-0006: UI architecture

**Status:** accepted (2026-11-04) · **Spec:** UI-007…UI-034

## Decision
* **Toolkit:** egui/eframe (immediate mode, pure Rust, runs native and as WASM).
* **Docking:** `egui_stack` (the maintained continuation of `egui_dock`; `egui_dock` 0.21 still targets egui 0.36)
  provides dockable tabs and floating windows for navigators, property overview and editors (UI-015…017). It is
  wrapped in our own `dock` module so it can be swapped (fallback: `egui_tiles`, no floating windows). Layouts are saved
  as named **workspaces** (UI-033). Verified 2026-11-04: eframe 0.37 + egui_stack 0.22 + egui_kittest 0.37 + rusqlite
  (bundled) resolve to a single egui 0.37.
* **UI tests:** `egui_kittest` drives the UI headless (click, type, query widgets) so UI Acceptance lines become tests.
* **Ribbon:** a custom egui ribbon with tabs, groups and buttons generated from the `ActionRegistry` (ADR-0003),
  plus a quick access toolbar and a find-command field (UI-008…011). The ribbon layout is data (TOML) so it can be
  customized (UI-028/029).
* **Backstage:** the File tab opens a full-window backstage view (UI-014, PRJ-014).
* **Strings:** all UI text goes through a translation lookup (`tr("key")`) backed by per-language TOML bundles (UI-049).
* **Crate split:** `seized-core` (model, properties, commands; no UI, no I/O), `seized-store` (SQLite, files),
  `openplan-app` (egui), `openplan-cli` (headless). New crates are added per the roadmap as areas grow.
