# ADR-0152: Viewer markups, their notifications and the 3D area

* Status: accepted (sending comments of production orders: ADR-0296)
* Date: 2026-11-23
* Task: T9.15 (spec CLD-078 … CLD-082)
* Builds on: ADR-0143 (glTF), ADR-0146 (server, accounts, teams), ADR-0147 (web viewer)

## Context

Reviewers mark up a published project version in the browser:

* red-linings: comments of several drawn elements with a status workflow (Draft, Review, Approved, Done, Rejected)
  that mails members when a red-lining enters Review or is rejected;
* green-linings: personal progress marks, public or private;
* personal defaults (pen, templates, green visibility) and organization-wide text templates;
* project-level notification targets, members blocking themselves, red-lining-level recipients and an assignee.

They also look at the enclosures in 3D with a navigation cube.

The self-hosted server (ADR-0146) has no mail transport. Building SMTP into it (credentials, TLS, retries, bounce
handling) is a dependency and an attack surface the operator may not want; most operators already run a mail relay.

## Decision

### The rules are one module

`seized_core::markup` holds every rule as a plain function, tested once: who sees a red-lining or green-lining, who
may edit and delete it, who may delete all of a version's markups, which mails a status change sends, the 100-member
team limit, and the navigation cube's view directions. The server calls them; it adds storage and identity.

### Storage

* Markups belong to a **viewer version** (ADR-0147: "markups per project version"). A version's rows go when the
  version goes, so deleting the latest version leaves the previous one current with its own markups (CLD-076).
* One table holds both kinds. Each row has the columns the server filters on (kind, creator, status, private) and
  the markup itself as JSON (`markup::Redlining`, `markup::Greenlining`). Elements are never queried one by one.
* Read marks, project notification targets, blocked members, text templates and personal settings are rows of their
  own.

### Notifications are an outbox

* A status change computes its mails with `markup::mails`. The server writes them to a **mail outbox** table
  (recipient address, subject, time). It does not send them.
* The operator relays the outbox: `seized-server mails --data DIR` prints the pending mails as JSON lines and marks them
  sent. Administrators can also list them over the API.
* Recipients must already have the project (CLD-080): adding a notification target that has no grant on the project's
  item is refused. A team of more than 100 members is refused when added and skipped when mails are computed, in case it
  grew afterwards.

### The 3D area

* The viewer form carries one glTF model per layout space (`Form.models`), written by the desktop when publishing with
  the 3D export's own meshes (ADR-0143).
* The viewer draws them with a small hand-written WebGL renderer: the embedded buffer, flat shading, orbit, pan and
  zoom by mouse and touch, picking by an id-colour pass to hide an object. No 3D library is loaded.
* The navigation cube divides each face into 3 × 3 cells. A cell at offsets (i, j) on the face with normal n names the
  target n + i·u + j·v: centres are faces, sides are edges, corners are corners, so the 26 targets of
  `markup::cube()` come from one rule and a corner gives the isometric direction.

## Consequences

* No mail is delivered until the operator relays the outbox; the KNOWN-GAPS row says so.
* The desktop client does not show markups; the spec's client-side red-lining display stays a gap.
* glTF models without materials render in the viewer's own colours.

## Amendment (T11.57): job mails and the relay

* **The outbox also carries job mails** (ECS-038, ECA-031): a job server started with `--mail-on-success` and/or
  `--mail-on-failure` queues, for each finished job, one mail to its definition's `successMailRecipients` or
  `failedMailRecipients`, from `--mail-from`, with a subject and HTML body filled from templates (`{{name}}`,
  `{{state}}`, `{{folder}}`, `{{log}}`; `--mail-templates DIR` replaces the built-in ones). The outbox gains a sender
  and a body column; an older data directory's outbox is upgraded when the server opens it.
* **The relay is a command** (`seized-server mails --relay "COMMAND ARGS" [--from ADDRESS]`): each pending mail goes
  to it as a MIME message on its standard input (`sendmail -t` reads that), and is marked sent only when the command
  succeeds, so a failing relay loses nothing. Without `--relay` the JSON lines of the original decision stay.
* **The program sends through a relay command too** (ECU-080): `config.send_mail` builds the message (HTML,
  attachments in base64) with `seized_core::mail`, refuses it before anything happens when an attachment is
  missing or a folder, and hands it to the command of the setting `user.mail.relay_command`. A user name and
  password given to the command reach the relay as `SEIZED_MAIL_USER` and `SEIZED_MAIL_PASSWORD`, never on its
  command line. The desktop program does not speak SMTP, for the reasons above; the server does for the comments
  of production orders (ADR-0296).

## Amendment (2026-12-24, T14.31)

* **An attachment is a file on the server**, up to 100 MB, stored by its hash like every other content. It goes with its
  red-lining. Pictures are shown in the page, everything else is downloaded.
* **Drawing has undo, redo, cut, copy and paste** for the elements of the active red-lining; files are not copied.
* **The desktop shows red-linings** in its viewer window, where their status can be changed. Hidden markups come back
  when the project gets a new version or somebody adds one.
* **3D models have their colours** in the published form. A click marks an object and shows its name.
* Mails go out as the operator configured them ([ADR-0301](0301-accounts-and-organizations.md)).
