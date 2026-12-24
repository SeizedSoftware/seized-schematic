# ADR-0305: Machine documentation stands on the stored files

**Status:** accepted (2026-12-24) · **Spec:** CLD-051 to CLD-059 (T14.31) · **Builds on:** ADR-0148, ADR-0304

## Context

The machine documentation keeps files for the people who service a machine: found by a code on its enclosure, shared
with members, sent to customers. A project in it is at the same time a project in data management and in the web viewer,
and a red-lining made in one place has to show in the others.

## Decision

**Documentations have tables of their own** (locations, documentations, folders, files, versions, enclosures,
components, shares, sent copies). The contents of the files are blobs by hash, as everywhere on the server, so a copy
that is sent or put into a second documentation takes no space.

**A project is one stored item**, in the data management folder `Machine documentation`. Files of the same project name
lead to the same item, but only among documentations the caller can see. A project of that name in a documentation
nobody shared with them gets an item of its own. Otherwise an upload would replace, and a name would reveal, what they
have no right to. Each file also keeps the archive itself: when somebody deletes the project in data management, the
next opening stores it again.

**The first opening publishes** through the program the server runs (ADR-0304).

**The server reads the codes.** The page sends the camera's picture or an uploaded one and gets the text back. The
server also draws the codes. The browser's own code reader is missing in several browsers, and a second reader in script
would have to be kept beside it. The pictures are not stored.

**Three kinds of code are told apart by their text.** A documentation's code is an address on this server with a random
part. A type plate is read from the common spellings: lines of names and values, or the fields of a web address. What
has none of these is taken as the plate's serial number, and the page shows the fields before anything is saved.

**The sticker is made in the browser**, as a PDF with one grey picture at 600 dots per inch. The preview, the picture to
drag out and the PDF are the same drawing.

**The ZIP archive has the newest version of each file** in folders as in the documentation, and a file
`documentation.json` with the details. It can be read without this program and imported again.

**A copy sent out** is taken from the state at that moment and goes to an address, not to an account. Only somebody
signed in with that address, confirmed, sees it; an access token does not. When the sticker goes with it, the import
moves the code to the recipient and the sender's documentation gets a new one in the same transaction.

## Alternatives considered

* **Documentations as folders in data management.** Their rights differ (a share is for a whole documentation, a guest
  receives copies), and every folder operation would have to know about both.
* **One item for each project name in the organization.** Simpler, but it opens a project to people it is not shared
  with.

## Consequences

* Two people who see different documentations can have two projects of the same name in the viewer.
* Browsers give a page the camera only over HTTPS. Without it, a picture can be uploaded.
* The older versions of a file are not in the ZIP archive.
