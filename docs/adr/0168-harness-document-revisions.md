# ADR-0168: Harness document revisions

**Status:** accepted (2026-11-24) · **Spec:** HPRJ-013, HPRJ-014, HPRJ-015, HPRJ-049 (T10.73) · **Builds on:**
ADR-0155 (harness projects), ADR-0158 (nailboards), ADR-0034 (change protection)

## Context

A harness document is a `harness_document` object in the project document, with its contents below it. A
nailboard or cable drawing also owns a page under the project root, named by its `PAGE_KEY`. A revision is a
read-only snapshot of a document, kept below that document. Revising a workspace or workdesk also revises the
nailboards, cable drawings and reports derived from it. The revised derived documents must describe the revised
3D document, not the live one, which keeps changing. A revision can be deleted, promoted to a new editable
document, and exported like a document.

Today, copying a document copies only its subtree. A copied nailboard then shares its page with the original, and
deleting a nailboard leaves its page behind.

## Decision

* **A revision is a `harness_revision` node below the revised document.** It holds copies of the document and of
  its derived documents, made in one copy with one id map. References between the copied objects therefore point
  at the copies: a revised nailboard's sources name the revised workspace, and its page elements name the revised
  workspace's objects. The node and every copy carry the version suffix, for example `Workspace 1[1.0]`. The
  original counts the revisions it has made, so a revision made after a deletion gets the next minor version.
* **A document owns its page.** Copying a node copies the pages of the documents below it, in the same id map.
  Deleting a node deletes those pages. This applies to every copy and delete in the structure tab, not only to
  revisions.
* **Read-only is a commit guard, like change protection.** The guard refuses a property change on any object
  below a revision node, or on the page of a document below one, or on that page's elements. It also refuses an
  insert below such a document or page. Removals pass, so deleting a revision and undoing work. An insert directly
  below a revision node passes too, because that is what undoing the deletion of one revised document does. The
  structure tab offers no Add on revision nodes.
* **Promote copies the revised document into its variant's group**, with a free name `<name>_<n>`, and drops the
  suffix. The revision stays.
* **Batch Update** updates every out-of-date nailboard and cable drawing below the chosen node. Revised documents
  are skipped. Reports are derived when shown (T10.13), so they are never out of date.
* **Document export is a JSON file of the document's objects, its pages and the parts they use.** It is written
  with the complex-entity entries and the parts copying of HWS-034. Import gives fresh ids and the name
  `<name>_<n>`. It lands in the group of the document's kind; a revised document lands in the group of its own
  kind, without the suffix.

## Alternatives considered

* **Store revisions as separate files.** In a project that is one document (ADR-0155), a revision in the same
  document is copied, guarded, undone and shared like everything else. A separate file would need its own locking
  and its own undo. A deleted revision's space comes back when Clean up compacts the database (T10.32), as
  HPRJ-014 expects.
* **Mark each revised object read-only.** A flag on every object would have to be set on every insert. Finding the
  revision node among an object's ancestors is cheaper, and nothing can forget to set it.
