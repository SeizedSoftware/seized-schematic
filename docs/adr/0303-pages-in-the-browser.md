# ADR-0303: The server's pages in the browser

**Status:** accepted (2026-12-24) · **Spec:** CLD-001 to CLD-003, CLD-007 to CLD-014, CLD-016 to CLD-025, CLD-070 to
CLD-082 (T14.30) · **Amends:** ADR-0147, ADR-0199, ADR-0228

## Context

The viewer, the downloads and the job server had a page each, with its own look, its own scripts inside the page and an
access token typed in. Accounts (ADR-0301) need pages of their own, and a sign-in that opens all of them. With the
sign-in in a cookie, a script that somebody smuggles into a page would act as whoever opens it, and the viewer shows
drawings that others published.

## Decision

**Plain files without dependencies**, in `crates/seized-server/web/`, compiled into the server and listed in one table
(`pages.rs`). `shell.js` holds what every page shares: asking the API, the language, the header with the notifications
and the cloud menu. A page is a small HTML file and a script that fills it.

**One content security policy for all**: scripts only from files of the server, requests only to the server, no frames but for
a file the page itself has read (a PDF).
So nothing that people write or publish can run, whatever it holds. Texts are put into the pages as text; the published
drawing is the only foreign markup, and styles inside it are allowed because every drawing has them.

**One way in**: the account's sign-in. Whoever has only an access token, as on a job server for one computer, types it
in instead; it stays in the browser's tab.

**German and English**, after the person's setting, else the browser's. The English text is the key, as in the desktop
program; `de.js` has the German ones, those of the server's messages included, and a test names what is missing.

**Offline viewing** (CLD-077): the service worker keeps what the viewer consists of and nothing else. Projects somebody
keeps lie in a cache of their own with the list of them. Signing out deletes it, and so does another person's sign-in.

**Mailed links** carry their secret after `#`, which no server log sees, and the page takes it out of the address. A
program's code is typed in by the person and is in no link.

## Alternatives considered

* **A framework** (React, Vue). It brings a second build chain and hundreds of packages into the supply chain of a
  server that holds credentials, for a dozen forms.
* **Pages rendered by the server.** Every form would need a second way beside the API, with protection of its own.
* **Cleaning the drawings.** A filter that misses one trick is open; the policy closes the whole class.

## Consequences

* The pages need a current browser. There is no page without JavaScript.
* A text built at run time is not found by the test: each text is a literal in `T`, `L` or `t9n`.
