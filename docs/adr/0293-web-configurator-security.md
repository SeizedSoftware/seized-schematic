# ADR-0293: The web configurator faces strangers

**Status:** accepted (2026-12-23) · **Spec:** ECA-005, ECA-006, ECA-059, ECA-064, ECA-066 (T14.27) · **Amends:**
ADR-0187, ADR-0200

## Context

The web configurator (ADR-0187) has no sign-in: whoever reaches its address gets a session. It listened on every
address of the computer and had never been reviewed. The review found that it trusted the browser:

* A post could write an input or press a button that the page showed read-only or did not show at all.
* Text beginning with `=` became a formula. Formulas read environment variables, files and data sources, so a visitor
  could read from the server what the model's author never offered.
* Every request without a cookie copied the model and opened an engine, without a limit.
* Error pages named folders of the server, a password input sent its value back in the page, and a `browser` element
  could become a `javascript:` link from text a visitor had typed.
* Downloads were found by file name alone, so the second of two files of one name could not be fetched, and links in the
  output folder were followed.

## Decision

* **It listens on `127.0.0.1`** unless `-Dconfigurator.bind_address` names another address. Reaching it from outside is
  the reverse proxy's task, which also has the certificate.
* **One rule draws a page and takes a post.** The element a post names is looked up through the same visibility and
  read-only conditions as the page, so what is not offered cannot be used.
* **A browser sends values, never formulas**, in the desktop's browser renderer too.
* **At most 50 sessions** (`-Dconfigurator.max_sessions`). When all are taken, the one idle longest whose visitor has
  sent nothing gives way; when all are in use, a new visitor is told to try later. Sessions left by a crash are removed
  at the next start, so the folder of the session models belongs to one service.
* **Pages carry a Content-Security-Policy** that allows the page's own script and no other, no frames and posts only to
  where the page came from. They are not cached, and no address is passed to other sites. The session cookie is `Secure`
  when the public address is `https`.
* **A fault's reason goes to the log**, not to the browser, and a fault in a request ends its session, not the service.
* **Downloads are exactly the files the page lists**, by their path in the output folder.

What a page's actions do is still the author's choice: a command that takes a file name from an input lets visitors
name files. `docs/web-configurator.md` says so.

**Backups** (ECA-066): an archive can hold only what changed since another one. Since the full one it is a differential
backup, since the last one an incremental backup. It names the archive it builds on by its SHA-256 and lists every file
the folder held, so restoring in the wrong order or with a gap is refused before anything is written, and deleted files
stay deleted.

**Debugging** (ECA-064): there is no debug port. The reference's option starts a debugger inside its virtual machine; a
native program is attached to from outside (`gdbserver --attach`), without an open port in the service.

## Alternatives considered

* **A sign-in for the web configurator.** Its use is a public product page. Where visitors must be known, the proxy
  can ask for it.
* **Keep listening everywhere and only warn.** Existing deployments behind a proxy do not need it, and one that forgot
  the proxy would stay open to everyone.
* **A limit per address.** Behind the proxy every visitor has the proxy's address, and trusting a header that names
  another is a hole of its own. The proxy can limit by address.

## Consequences

* An installation reached directly from other computers must add `-Dconfigurator.bind_address=0.0.0.0`.
* A browser session can no longer enter a formula. Forms that relied on it need an action.
