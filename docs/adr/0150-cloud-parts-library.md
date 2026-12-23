# ADR-0150: The cloud parts library

* Status: accepted
* Date: 2026-11-21
* Task: T9.11 (spec CLD-060 … CLD-066, CLD-068, CLD-069)
* Builds on: ADR-0146 (online services), ADR-0148 (blobs), ADR-0149 (cloud parts databases), ADR-0071 (accessories)

## Context

The parts library is a product of its own beside the data-management parts databases (ADR-0149). Its elements are
parts with variants, documents, accessory lists and accessory placements. Each element has a **Draft** state and a
**Released** state:

* Designers see and edit drafts.
* Users see released elements only.
* Editing a released element makes it a draft again.
* Discarding the draft restores the last release.

Collections group parts and can be shared with all users. The desktop client takes a collection as its parts source,
write-protected, and uploads local parts into the library.

A cloud parts database (ADR-0149) is one file with revisions. That cannot carry a draft and a release per element,
visibility by role per element, or validation status per element. The library needs element-level records.

## Decision

### Elements on the server

* **One table of elements**, one row per element. Each row holds:
  * the element's kind: part variant, document, accessory list or accessory placement;
  * its key: part number and variant for parts, the name for the others;
  * its **draft** and its **released** content, each as JSON or empty;
  * its validity and the reasons for it;
  * who changed it last, and when.
* **Content is a property map**: property key to text. Parts use the desktop's own property keys, so parts move between
  the library and parts databases without translation. Lists and placements add ordered entries. Documents add the
  SHA-256 of their file (ADR-0148 blobs).
* **State**:
  * an element is Draft while it has draft content;
  * it is Released when it has released content and no draft;
  * a part shows the merged state of its variants.
* **Operations**:
  * create (Draft);
  * edit (makes a Draft from the released content when there is none);
  * release, which copies the draft into released and clears the draft;
  * release all of a collection;
  * discard the draft (refused when the element was never released);
  * duplicate under a new key (Draft, optionally keeping the copied part's collections);
  * delete.
* **Release and references**: releasing an element whose references are still unreleased is refused and the refusal
  names them. "Release all" releases the referenced elements too.
* **Delete and collections**: deleting a part refuses while a collection holds it. References from other elements stay
  as dangling names.
* **Validation** sets Valid or Invalid on every write. An element is Invalid when it has:
  * a mandatory field (the part number) empty;
  * a quantity value whose unit `seized_core::units` cannot read;
  * a name in use twice.
* **Accessories**:
  * a part whose `part.part_is_accessory` is set owns no accessories;
  * an accessory list takes only parts flagged as accessories;
  * both rules use the editor's key and the same refusal.
* **Document names** refuse `/ : * ? " < > |`; runs of slashes collapse.

### Visibility and roles

* Library roles are the data-management roles read through `cloud_access::Role`:
  * Admin and Designer are the library's Designers;
  * User and Guest are its Users.
* **Users never see drafts.** An element that has only a draft is hidden from them, and a released element shows its
  released content. Lists, searches, collections and downloads all go through one visibility function.

### Collections, search and settings

* **Collections** hold part numbers. A collection is shared with every user or is visible to Designers only. Removing a
  part from a collection leaves it in the library.
* **Search** runs on the server:
  * text over the part number, type number and designation;
  * filters on manufacturer, product group, record type and validity;
  * sorting by creation date, modification date or name, either way.
* **Saved filters** are stored per account.
* **Library settings** are per account and returned with every read: decimal separator and decimal places. Values are
  shown through `cloud_library::format_number`, so 1.5 reads 1,5 under the comma setting (CLD-060).

### The desktop client

* **Using a collection** writes its released parts into a local parts database file in the configuration directory and
  makes it the parts source. The source kind is `library`. Its session is read-only, so editing a library-sourced part
  is blocked (CLD-065).
* **"Update from library"** rebuilds the file from the current releases.
* **"Delete local library data"** removes it.
* **Uploading local parts** (Designers only) creates or edits library drafts from the local parts' properties. A part
  whose number is in the library becomes a new draft of it.

## Consequences

* Library and parts databases share property keys, so a part's data reads the same everywhere.
* Elements are rows, so release state, visibility and validity are per element, as the spec asks. The price is that
  the desktop sees the library only through a generated file, rebuilt on update.
* Out of this ADR:
  * the catalog portal and its search results and imports (T9.13);
  * migrating a library into parts databases (T9.12);
  * the browser pages: the library is reached through the API and the desktop client.
