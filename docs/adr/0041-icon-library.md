# ADR-0041: The icon library

**Status:** accepted (2026-11-06) · **Spec:** UI-009, UI-010, UI-011, UI-020

## Context

Commands show as text: the ribbon, the menus and the find-command list have labels only, and the quick access
toolbar improvises with five Unicode glyphs and a coloured dot for everything else. UI-010 has the ribbon shrink to
icon-only buttons, and UI-020 gives the navigators an icon vocabulary. The owner requires that no icon can become a
copyright dispute: nothing copied or traced from another product, and only icons we have the
right to use.

ADR-0006 builds the UI on egui. Commands are actions with stable string ids (ADR-0003), 199 of them offered to users
today.

## Decision

* **Tabler Icons as the base set.** [Tabler Icons](https://tabler.io/icons) (MIT, outline style, 5,203 icons in
  3.50.0) supply every command icon they cover. MIT allows use, change and redistribution in a commercial product;
  its condition is the notice, so `icons/LICENSE-tabler.txt` ships in the repository and the About box shows it. A
  new release is adopted deliberately, never fetched at build time.
* **Own icons in Tabler's style for the rest.** Electrical and Seized-specific commands (coil, terminal, terminal
  strip, cable, device, device and structure boxes, macro, symbol library, connection point, dimensions, …) are
  drawn for Seized Schematic on Tabler's grid: `viewBox="0 0 24 24"`, stroke 2, round caps and joins, one colour
  (`currentColor`). Command families take a badge in the lower right quarter on a reduced base (new, delete,
  properties, export, import, update, …), on Tabler bases and own ones alike.
* **One SVG per command.** `crates/seized-schematic/icons/<action id>.svg`. `icons/SOURCES.toml` records each
  icon's origin: `tabler` (verbatim, with its Tabler name), `tabler-derived` (a Tabler icon reduced with a badge) or
  `own`. Icons outside the commands (the navigators' vocabulary, UI-020, and small markers and buttons) live in
  `icons/ui/<name>.svg` under the same rules, each named by a constant in `icons::ui`; an unused constant fails the
  build's dead-code check, a file without one fails a test. The icon cache lives in each egui context's data, so
  any widget draws an icon through `ui` alone.
* **Rendering.** `egui_extras` with its `svg` feature (resvg) rasterises an icon once per pixel size, at the
  screen's pixel density, into a white coverage texture; the widget tints it. Icons are drawn a third larger than
  the button text and in the strong text colour, so they read at a glance; disabled commands dim them like their
  labels. A build script embeds every file and lists it by id, so adding an icon is adding its file.
* **Where icons show.** Ribbon and menu commands show the icon before the label; the quick access toolbar shows
  icons alone (the label stays the tooltip and the accessible name). The label remains the button's accessible name
  everywhere, so screen readers and UI tests address buttons by text, never by picture.
* **Provenance rule.** An icon is either a Tabler icon (or derived from one) or drawn from scratch for Seized
  Schematic. Nothing is taken from another product or from a set whose licence we have not adopted by an ADR.
  Icons carry no embedded images, fonts, text elements or external references.
* **Enforced by tests.** Contract tests fail when a registered command has no icon or an icon names no command,
  when `SOURCES.toml` does not list exactly the icon files with a known kind, when the licence file is missing, and
  when a file breaks the style rules (24 grid, stroke 2, single colour, no images, text, fonts, scripts, styles or
  references) or does not render.

## Alternatives considered

* *Icons drawn entirely in-house (the first version of this ADR):* fully ours, but 199 hand-drawn icons came out
  thin and vague next to a mature set, and every future command would need a new drawing. Replaced at the owner's
  request.
* *Phosphor (MIT):* the most polished look and bold weights that read well small, but 1,512 icons and no
  electrical ones, so more of the set would be own drawings in a style harder to match. Compared on a sample sheet
  of 36 commands; Tabler chosen for coverage, including `circuit-*` icons.
* *Lucide (ISC), Material Symbols (Apache 2.0):* fewer icons, or a look tied to another product.
* *An own vector format painted directly by egui:* no dependency, but no standard editor for contributors.
* *Emoji and symbol fonts (the stand-ins so far):* their look depends on the font, and many commands have no
  fitting symbol.
* *Icons as glyphs of a private font range (`SvgGlyph` rasteriser):* the icon would become part of the label text,
  changing every button's accessible name.

## Consequences

* `egui_extras` gains the `svg` feature: resvg, usvg and their parsers join the build.
* A new command needs an icon (and its `SOURCES.toml` line) before the contract tests pass.
* The About box carries the Tabler licence notice.
* The quick access toolbar's glyphs and coloured dots, the navigator's emoji and the other pictographs (folders,
  favourites, warnings, remove buttons) go. Navigator rows show one icon per fact, each with its own tooltip and
  accessible name; the icons of objects that do not exist yet (parts, function templates, PLC boxes, cables,
  plugs, terminal strips, shields) come with those objects.
