# ADR-0229: The user manual and context help

**Status:** accepted (2026-12-23) · **Spec:** UI-004, UI-005 (T14.6) · **Builds on:** ADR-0041 (files embedded by the
build script)

## Context

A user must learn the program without reading its source: a manual in English and German, F1 for the topic of the
dialog at hand, a search, and tables of commands, properties and shortcuts. The program works without a network, so
the manual has to as well. A manual drifts from its program unless something fails when it does.

## Decision

* **Markdown files in `docs/manual/<language>/`, embedded by `build.rs`** and shown in a window of the program. The
  same files read well on a code hosting page. `help.rs` reads the part of Markdown the manual uses; anything else is
  an error with its file and line, which the tests report.
* **Chapters have three parts:** Basics (the idea), Proceed as follows (steps), Reference (details). `README.md` is
  the start page, and the order of its links is the order of the chapters.
* **A topic is an anchor and a `###` heading.** Its address, `chapter#topic`, is the same in every language, so the
  language switch stays on the topic and a copied address (`seized-help:/de/cables#numbering`) opens it in Search.
* **A topic names what it documents** in a comment above its heading, in the English file only:
  `<!-- help: Filter; #search_results; panel:Devices; backstage:Open -->` is a window title, a fixed window id, a
  panel and a backstage page. F1 takes the topmost visible window that a topic names, then the panel in focus, then
  the start page. Windows are recognised by the id egui gives them, so no dialog has to know about the help. A window
  whose title varies gets a fixed id; one whose id varies calls `help::name_dialog`.
* **The reference tables are made when the manual opens**, from the action registry with the user's own shortcuts and
  ribbon, the settings registry, the check rules and the property registry. The text names a command as
  `{cmd:page.new}`, which becomes its place in the ribbon and its shortcut.
* **A command the text names can be run in the window.** `{cmd:…}` of a command that only scripts can call is an
  error. 55 commands had no place on the ribbon and were not offered by the find-command field either, though
  they need no arguments, and some had no other way in the window: the field offers them now. A customized button
  still runs only what ADR-0092 lets ribbon customization offer.
* **Bold means a text of the interface.** It must be a text of the program, and the German manual must show its
  German translation.
* **Contract tests** (`src/help/tests.rs`) hold this together: every window, modal, panel and backstage page in the
  source has exactly one topic and no topic names one that is gone; both languages have the same topics; every link
  leads to a topic; bold texts are the program's. They run in CI with the other tests.
* **The search** wants every word of the query, as a word, the start of one, a synonym (`synonyms.md`) or, when
  nothing else fits, with a typing mistake; quotes keep a phrase and a minus leaves topics out.

## Alternatives considered

* **A web site or a PDF.** The program's texts, shortcuts and ribbon would be those of the default installation, F1
  would need a browser, and the text could not be tested against the program.
* **mdBook or a Markdown crate.** Another tool or dependency for a dozen constructs, and it would accept what the
  window cannot show.
* **Generated reference files in the repository**, as `docs/actions.md` is. They would show the delivered shortcuts
  instead of the user's, twice, once for each language.

## Consequences

* A new dialog fails the tests until a topic in both languages describes it; a renamed label fails them until the
  manual follows.
* The manual cannot hold pictures yet.
* Whether the text is right is still up to its author: the tests know names, not behaviour.
