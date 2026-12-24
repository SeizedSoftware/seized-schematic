# ADR-0301: Accounts, organizations and roles by product

**Status:** accepted (2026-12-24) · **Spec:** CLD-001 to CLD-003, CLD-007, CLD-009 to CLD-013, CLD-016 to CLD-025
(T14.30) · **Amends:** ADR-0146, ADR-0151, ADR-0311

## Context

The server knew members of an organization with one role each, and tokens an administrator handed out. Nobody could
register, sign in with a password, or be in two organizations, and one role opened the same in every product.

## Decision

**A person and a membership are two things.** An `identities` row is a person with their profile, settings and ways to
sign in. An `accounts` row stays what projects, grants and orders refer to, and is now that person's membership of one
organization. It stays when somebody leaves, so what they made keeps an author, and comes back when they return.

**Roles are per product** (`account_roles`), and the roles a product has are fixed in `cloud_accounts::Product`. A
request's path says which product it is for; the caller gets the role in that product and is refused without one. Handlers
keep asking one role as before. Where a role comes from (by hand, a team, the default template) is stored with it, so
that leaving a team takes only what the team gave.

**An older database is converted at the start.** Each role becomes the roles that open the same as before, the first
administrator the main administrator, each organization a company organization.

**Workers have a role of their own**, which ADR-0311 left to this portion. Administrators have it after the conversion.

**Company organizations come from the operator** (`seized-server company`). Their serial number is a secret that lets
the first person register as main administrator, not a licence: nothing in the desktop program asks for it (SYS-017).
Everything the specification ties to a licence type is open to every company organization.

**Registration is closed unless the operator opens it** (`--registration open`): most servers belong to one company.
Invited people and those with a serial number always can register. Free organizations exist on open servers only, ten a
person.

**Sign-ins.** A browser keeps its secret in a cookie that no script reads and no other site's request carries; it counts
only together with a header a page of the server sets. A program signs in with a password or by a code the person
confirms in the browser, and gets a bearer secret for 30 days. The database holds hashes of all of them.

* Passwords are stored with Argon2id. They have at least ten characters and no rules about their composition.
* What changes the sign-in, deletes something for good or creates a token needs a proof of the person within the last
  five minutes. Switching two factors off always needs the password and a code.
* After five failures each further try waits, up to a quarter of an hour, counted per address and client together, so
  that nobody locks out somebody else. An address takes 200 failures a day from all clients, a client 100 an hour.
* A code by mail belongs to the request that asked for it, and only that request's failures use it up. A code that opens
  an existing account has twelve letters; six digits do where there is nothing to take over.
* A program's sign-in lets no other program in, and approving one needs a proof and the code typed by the person.
* Ten recovery codes are shown, of which five work, as CLD-011 asks.

**What strangers can use up is limited**, because an open server answers everybody: requests per client, mails per
address, invitations per organization, waiting mails, and the storage of a free organization. A client is a network
address (for IPv6 the /64 network), taken from `X-Forwarded-For` only when a known proxy sent it. Slow work (password
hashes, providers, directories) has a small number of places of its own each; who waits too long is told to try again.

**A token never outlives its reason.** Tokens end when a person takes over the membership they were made for. Members
without a sign-in ("machines") exist in company organizations only, and those who manage members see and delete all
their tokens.

**Mails** go into the outbox of ADR-0152 without an organization, so that no administrator reads another person's code,
and are deleted once sent. The sender is always the operator's; an organization's own address is where answers go. A mail
the relay refuses is tried again later and later, and given up after 14 times. `--mail-relay` sends them every five seconds: somebody waits for the code.

**Deleted organizations** stay 30 days and are then removed with everything of theirs. The removal follows the foreign
keys, so a table added later is not forgotten.

## Alternatives considered

* **Roles only in the desktop's four levels.** CLD-018 has products without some of them, and CLD-012's tokens are for
  one product.
* **Signed tokens instead of rows.** They cannot be ended at once, which leaving, a new password and deleting need.
* **Locking an account after failures.** Anybody could lock out anybody. With the wait somebody can still delay a person;
  a new password by mail ends the wait.
* **Waiting per address alone.** This was the first version; the review of T14.30 showed that five wrong passwords every
  quarter of an hour kept anybody out.

## Consequences

* A member an administrator added by hand works as before, with a token. Once a person has taken the membership over,
  only they create tokens for it.
* The mails need `--url` and a relay. Without them invitations show as not sent.
* Pinning a concurrent licence to a user (CLD-019) has no meaning without licences. The optional seat server (T14.32)
  may bring it back for seats.
* A directory policy can lock an organization out, so only its main administrator sets it, and the operator can undo it.
* Known and accepted: many computers together can still use up an address's 200 failures a day. A token made before an
  organization tightened its policy goes on working until it expires or is deleted. Somebody who gets a former member's
  mail address, and is invited again, takes over the former membership, as the returning person would.
* Client secrets of providers and the short-lived directory permission lie in `server.db` in clear text: a key beside
  the file would protect nothing. The file is the server's user's only.
