# ADR-0296: The server sends comments through the mail server of the settings

**Status:** accepted (2026-12-24) · **Spec:** BLD-033, BLD-050 (T14.28) · **Amends:** ADR-0152, ADR-0213

## Context

The production settings ask for a mail server with its port, encryption and password. Comments still went to the outbox
of ADR-0152, which waits for the operator to relay it. An administrator who filled in the settings had every reason to
believe that mail was sent.

## Decision

* **A comment is sent when the user sends it**, through SMTP with `lettre` (MIT), and the user learns at once whether the
  mail server took it. With no mail server configured the request is refused and says so.
* **Encryption is what the settings say**: TLS from the start, STARTTLS required, or none. STARTTLS never falls back
  to an open connection. Certificates are checked against those of the operating system, so a company's own authority
  works once the computer trusts it.
* **A password is never sent over an open connection.** Such a combination is refused. The stored
  password is dropped when the address or the port changes, so that nobody can have it sent to a server of their own.
* **Nothing is queued.** A mail that cannot go now is reported; the user decides whether to try again.
* The conversation runs beside the database, with 15 seconds of patience per step, so a dead mail server does not hold up
  the workshop.

Notifications of the web viewer and mails of the job server keep the outbox: nobody waits for their answer, and they
are set up by the operator, not in these settings.

## Alternatives considered

* **The relay command of ADR-0152.** It needs access to the server's computer; the administrator of the workshop has
  only the settings.
* **Speak SMTP with code of our own.** The protocol is small, but its encryption and quoting are where such code fails.

## Consequences

* The server has one more dependency, and connects to the host its administrator names.
