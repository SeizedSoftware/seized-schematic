# ADR-0009: Fonts of texts

**Status:** accepted (2026-11-05) · **Spec:** GED-009, GED-053, GED-055

## Context
A text names one of ten font slots, not a font (GED-053). The company and each project fill the slots with fonts
installed on the computer; the project's entry wins where its font is installed, else the company's applies. Changing a
slot changes every text that uses it. Fonts are not stored in the project. Texts are also bold, italic or underlined
(GED-009). Output (PDF, print; T2.23–T2.26) will need the same fonts as the screen.

egui draws text with fonts it was given by name; it ships one sans and one monospace font. eframe's default
`system_fonts` feature already builds `fontique` (linebender) to find system fonts for characters egui's fonts lack.

## Decision
* **Slots are settings.** `company.graphics.font_1..10` (company layer) and `project.graphics.font_1..10` (project
  layer, ADR-0005) hold family names; empty means the built-in font. A new setting type `Font` lets the settings dialog
  offer the installed families with a preview. `seized_core::text::slot_family` resolves a slot: the project's entry
  if set and installed, else the company's, else the built-in font. Core takes "installed" as a predicate, so it stays
  free of any font library.
* **Installed fonts come from fontique, used directly.** It is already compiled into the app with the same features;
  depending on it adds no crate to the lock file. The family list is enumerated on first use (it takes a moment); a
  project whose texts all use the built-in font never enumerates.
* **Faces are registered with egui on first use**, one egui family per (family, bold, italic): the face nearest the
  style is chosen (`match_font`), memory-mapped, not copied. Until egui has applied it (start of the next pass, which the
  library requests) the text is drawn in the built-in font. Italic is slanted by egui only when no italic face exists.
  Bold has no synthesis: a family without a bold face draws bold texts regular, as does the built-in font.
* **Fonts reach the app through a `FontSource` trait.** The real source is the computer; tests use a fixed source made
  of egui's bundled fonts, because CI machines have different fonts installed.

## Alternatives
* *`fontdb` or `font-kit`:* each a new dependency doing what fontique already does in this build.
* *Bundling a set of fonts:* deterministic, but the spec has users pick installed fonts and other software (DXF/DWG,
  PDF viewers) refers to them by name.
* *Slots as project objects:* slots belong to company and project configuration, not to the drawing; settings already
  have both layers, export and import.

## Consequences
* A project opened on a computer without its fonts falls back slot by slot, never fails.
* Variable fonts are drawn at their default instance; weight from a variation axis is not applied.
* PDF output will resolve slots the same way and embed the face it finds.
