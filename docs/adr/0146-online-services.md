# ADR-0146: The self-hostable online services

**Status:** accepted (2026-11-20) · **Spec:** CLD-027…050, CLD-060…082, PART-038, MD-004, MD-006 (T9.8–T9.15) ·
**Builds on:** ADR-0064 (parts database), ADR-0105 (SQL Server stores), ADR-0117 (rights management)

## Context

The `[ext]` cloud requirements describe online companions to the desktop application:
* project data management (archives, folders, files, sharing);
* cloud parts databases and master data synchronised with local copies;
* a parts catalog portal;
* a parts library with a draft/release workflow;
* a browser project viewer with markups.

The spec's overview says the desktop application stays usable offline, that every service is reached through documented
HTTP APIs, and that the server parts are meant to be self-hostable.

Constraints from the codebase and the project's priorities:
* Everything else in the workspace is synchronous. The one async runtime (tokio, through tiberius) is used blocking,
  behind ADR-0105's SQL Server store.
* Dependencies are kept few. tokio, rustls, ring, sha2, rusqlite and serde_json are already built. An HTTP server and
  an HTTP client are not.
* Every service needs the same identity and the same permission rules (CLD-028, CLD-029), on the server, which enforces
  them, and on the client, which shows only what a role allows.
* The tests may use no network at all: the CI runner drops TCP on the loopback interface (seen in CI: a
  connect to `127.0.0.1` times out after ten seconds).

## Decision

### Crates

* **`seized-server`** (library and binary) is the self-hostable server.
  * HTTP with **`axum`** on the tokio runtime the workspace already builds (through tiberius). The server faces
    networks, so a maintained, widely used stack outweighs the smaller dependency of a synchronous server:
    `tiny_http` was considered and rejected, because it has had no release since 2022 and its maintained fork exists
    for CVE fixes. The database work runs in `spawn_blocking`. HTTPS is left to the reverse proxy a deployment puts
    in front (documented). The server binds to the address it is given.
  * State in **SQLite** through `rusqlite`, already a dependency: `server.db` in its data directory holds accounts,
    organizations, teams, tokens, folders, objects and share grants.
  * Large content (project archives, files, library documents) lives as files below `blobs/` in the data directory,
    named by their SHA-256. The database stores only the hash.
  * The JSON API is versioned under `/api/v1/`. Errors are `{"error": "…"}` with the matching status code.
* **`seized-cloud`** is the client the desktop application and the command line use.
  * HTTP with **`ureq`**, blocking, with rustls for `https://` servers.
  * Typed calls for every endpoint, sharing serde types with the server through `seized_core::cloud`.
* **`seized_core::cloud_access`** holds the permission model as plain functions, so client and server cannot disagree:
  * the four data-management roles (Admin, Designer, User, Guest);
  * internal grants Edit, Limited and View, and external grants Download and View;
  * grants capped by role, the highest grant winning, team grants reaching members, periods;
  * the operation matrix of CLD-028 and CLD-029.

### Identity (the minimal model the `[ext]` services need)

* An **account** has an e-mail, a display name and a role per product. Products: data management, parts library,
  catalog portal, web viewer.
* An **organization** owns its folders, objects, teams and members. A server can hold several organizations.
* A **team** is a named set of members. Grants to a team reach its members.
* **Personal access tokens** are the only credentials:
  * 32 random bytes, shown once, stored as their SHA-256;
  * scoped to an organization;
  * with an optional expiry.
  * The first administrator and their token come from `seized-server init`.
* Sign-in with passwords, federation, two-factor authentication, licensing and the organization administration pages are
  CLD-001…026, `[later]`, Phase 12. A deployment that needs them puts an identity-aware proxy in front.

### The desktop client

* The **Cloud** panel connects to a server: its URL and a token, kept in the user's configuration file, which is
  created readable by the user only. It shows the data-management view inside the application (CLD-027).
* The client never caches credentials elsewhere and never sends them except to the configured server.

### Tests

The client sends every request through a small `Transport` trait in `seized-core::cloud` (method, path, token, JSON
body in; status and body out). The application uses `seized_cloud::Http`, built on ureq. `seized-server::InProcess`
hands each request to the server's router directly (tower's `oneshot`), so routing, the token check, the handlers,
JSON and the error answers run exactly as over the network, without a socket. The server's integration tests and the
application's tests drive the server through `seized-cloud` over `InProcess`, against a temporary data directory.

What that leaves untested is ureq's own socket handling and the server's listener (`start`, `serve`): both are thin,
taken as they come from their libraries, and recorded in KNOWN-GAPS.

## Consequences

* New dependencies: `axum` (bringing hyper and tower) for the server and `ureq` for the client, plus two new crates.
  The desktop application links only the client.
* The permission rules are written once and tested once, against the spec's acceptance lines.
* What sits in Phase 12 stays out: password sign-in, federation, licensing, the dashboard. The `[ext]` services work
  with tokens alone.
* A server without a reverse proxy speaks plain HTTP. The deployment notes say so, and the client warns when a
  non-loopback URL is not `https://`.

## Amendment (2026-12-24, T14.30)

The program signs in through the browser, with a password or with a token, and keeps one connection for all its windows
([ADR-0322](0322-the-program-and-the-online-services.md)). Proxy, TLS version and certificates come from the network settings.
