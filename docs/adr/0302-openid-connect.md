# ADR-0302: Signing in with other providers' accounts

**Status:** accepted (2026-12-24) · **Spec:** CLD-003 to CLD-005, CLD-010, CLD-020 to CLD-022 (T14.30)

## Context

Organizations want to sign in with the accounts they have, from Microsoft Entra ID or Google Workspace, and to invite
users and groups from the directory. Both speak OpenID Connect, as do the providers companies host themselves.

## Decision

**One implementation of the authorization code flow**, with PKCE, state and nonce, for three kinds of providers: Entra
ID, Google and any other. The kinds differ only in who a token names and whether the provider has a directory. The
operator registers providers (`seized-server provider`), with the client secret read from a file.

**An ID token counts after every check of the standard**: signature by a published key (RS256, PS256 or ES256, never a
shared secret), issuer, audience, authorized party, time and nonce. The way back works once, and only in the browser that
set out.

**An account is found by the provider's own id**: tenant and object id at Entra ID, the subject elsewhere, never by its
address. A tenant's administrator can write any address into Entra ID, so its addresses open no invitation; the link in
the invitation's mail does. Addresses of other providers count when the provider says that it verified them. An account
is never linked to an existing person by itself: the person links it, signed in.

**Its address makes nobody a colleague either**: joining an organization by its numbers needs an address the server or a
trusted provider confirmed, or the organization's own directory. Somebody who left comes back by invitation only.

**A proof needs a fresh sign-in at the provider**: the server asks for one of the last five minutes and refuses an answer
that does not say when it was. Entra ID says it only with an optional claim the operator adds.

**Private accounts are refused**: Entra ID's consumer tenant, and Google accounts without a Workspace domain.

**The directory is read with the asking administrator's permission**, through Microsoft Graph, for as long as their token
lasts (an hour at most, in the database until then). The server has no access of its own to any tenant, so naming
another company's tenant opens nothing. Members and teams from the directory are marked and are changed there; *Refresh*
takes over what changed.

**The crates.** `jsonwebtoken` checks signatures; `ureq` and `ring` were there. A full OpenID Connect crate would add an
HTTP client of its own and many more crates for the few requests this needs.

## Alternatives considered

* **The server's own permission for the directory** (client credentials). It could follow changes by itself, but holds a
  standing key to every connected tenant, and needs a proof that an organization owns the tenant it names.
* **SCIM.** The directory pushes changes; it needs a paid Entra ID plan. It can be added beside this.

## Consequences

* Changes in the directory arrive when an administrator refreshes. Somebody blocked there cannot sign in again from
  then on, because Entra ID decides that. A sign-in they already have lasts up to twelve hours in a browser and 30 days
  in a program, unless an administrator deletes them or refreshes.
* Google does not say when somebody typed their password. For a linked Google account, choosing it again has to do as
  the proof of ADR-0301. It does only for accounts without a password.
* The tests run against a provider of their own that checks what a real one does. Entra ID and Google themselves were
  not tried: that needs a tenant and a registered program in each.
