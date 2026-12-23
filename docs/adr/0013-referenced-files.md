# ADR-0013: Referenced files

**Status:** accepted (2026-11-05) · **Spec:** PAGE-011, PAGE-026, PRJ-003, GED-043, GED-045

## Context
Three kinds of object refer to a file: external document pages (PAGE-011), hyperlink texts (GED-045) and images
(GED-043). Each can keep the file where it is or copy it into the project's data folder (`documents/` or
`images/<source folder>/`), where backups and basic projects carry it. The referenced file storage dialog (PAGE-026)
lists every such file with the date of the original and of the stored copy, and how it is stored: not stored,
manually copied (by the user) or automatically copied (by the program, e.g. when a basic project embeds it, PRJ-003).
Copying again updates a stored copy from its original.

Until now a copied file's reference became the stored copy's name, so the original was lost, and only images
recorded how they were stored (`image_storage`).

## Decision
* **Every object that refers to a file carries the same two properties** next to its own reference property
  (`external_document`, `hyperlink`, `image_file`): `file_storage` (not stored / manually / automatically copied) and
  `file_source` (the full path the stored copy was made from). `seized_core::files::FileRef` writes the three
  together, so a reference is never changed without its storage. Without `file_storage` (pages stored before this
  ADR) a stored reference counts as manually copied with an unknown original.
* **The reference stays the single source of truth for what is opened**: a relative reference points into the data
  folder, an absolute one at the original. `file_source` only serves updating and the dialog.
* **`seized_store::referenced` is the one place that knows the three kinds**: listing references, copying one into
  the project or updating it from its original, carrying stored files along when pages are pasted into another
  project, and embedding unstored files when a basic project or backup is written. Web and mail hyperlinks are not
  files and are never copied.

## Alternatives
* *A storage property per kind* (`image_storage`, `document_storage`, ...): three spellings of one thing, and every
  caller would branch on the kind.
* *A project-wide table of referenced files:* references would have two owners (the object and the table) that can
  disagree after undo, copy or delete; the properties travel with their objects for free.

## Consequences
* Master data that refers to images (symbols, forms, plot frames, Phase 3) adds its kind to `referenced` and shows up
  in the dialog without changes to it.
* `image_storage` is gone; it never reached a release.
