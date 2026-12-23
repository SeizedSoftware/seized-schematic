# ADR-0294: Where a job's callback may go

**Status:** accepted (2026-12-23) · **Spec:** ECS-046 (T14.27) · **Amends:** ADR-0199

## Context

A job request names a URL, and the server POSTs the finished job there (ECS-046). It took any http(s) URL. A definition
with a web service trigger takes requests without a token, so anyone who reached the server could make it send requests
to whatever it reaches and they do not: services on its own computer, the office network, a cloud provider's metadata
address. Redirects were followed, and a receiver that never answered held a thread for good.

## Decision

* **The operator names the addresses** (`--callback`, any number), each an origin: scheme, host and port. A request with
  a callback elsewhere is refused with 403, so the requester learns of it at once.
* **None by default**, as with the result folders (ADR-0311).
* **Checked again when the job finishes**: it may have been queued when the server allowed more.
* The URL is read with the parser the HTTP client uses, so both see the same host, and only a host and a valid port are
  accepted in it.
* **Redirects are not followed**, and a receiver has 30 seconds.

## Alternatives considered

* **Refuse private addresses only.** The receivers are mostly ERP and portal systems on the same private network, so it
  would block the use and still leave every public address. It also has to be checked against the address connected to,
  not the name, which can change in between.
* **Allow callbacks only with a token.** It closes the hole for strangers, not for a guest's token, and a
  program that starts jobs without a token could no longer be called back (ECS-046).
* **Allow by path.** A receiver's host is the boundary that matters here; a path adds rules for escapes and dots.

## Consequences

* Installations that use callbacks must add `--callback` for each receiver.
* A host the operator names is trusted, wherever its name leads.
