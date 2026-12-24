# ADR-0228: The release list, the update check and the compatibility table

**Status:** accepted (2026-12-23) · **Spec:** UI-002, CLD-014, SYS-002, SYS-011, SYS-012, ECA-016 (T14.5) ·
**Builds on:** ADR-0096 (add-ons), ADR-0146 (the server), ADR-0200 (feature modules)

## Context

The program should be able to say that a newer version exists (UI-002), and a company should be able to offer versions
from its own server (CLD-014), without the program ever needing the internet (SYS-017) or saying who asks.

## Decision

* **One JSON file, `releases.json`**, names releases, tools and add-ons with size and SHA-256 of each file. The release
  workflow writes it (`packaging/release_manifest.py`); any web server can hold it. `seized-server downloads` checks and
  loads such a folder into the company's own downloads area, for its signed-in users.
* **The check is a company setting and off** (`company.updates.check`, with the address in `company.updates.address`).
  On, the program reads the list once at start, in the background. The request carries the program's version and nothing
  about the user; a server's token goes to that server only. A failure is a line in the system messages' log, not a
  message.
* **Only HTTPS**, except on this computer, and a file whose checksum differs is deleted. The checksum comes from the same
  place as the file, so it guards against broken transfers; who made a file is what its signature says.
* **The download manager downloads and hands over**: the system's own installer opens. The program does not replace
  itself: a package manager or an administrator owns the installation.
* **Add-ons install from the list** into `addons/<id>` of the configuration folder after the licence is accepted, and
  register like any other (ADR-0096). The optional modules built into the program are switched in the same place.
* **The compatibility table is data** (`crates/seized-core/defs/compatibility.toml`), built in, shipped in every package
  and read by the self-check, the start and the *Updates and add-ons* window. "Tested" is only what the release workflow
  installed and ran. A remark on this computer's build is said once per version and build.
* **Parts data services answer the three newest series** (SYS-012): a request names its version in the `seized-version`
  header, and an older program is told to update. One that names none is answered, since browsers and scripts do not.

## Consequences

* The repository is private, so its releases are no public address: the website has to serve `releases.json` and the
  files at the default address before the check finds anything there.
* Activation keys, which CLD-014 lists beside the downloads, are not built: SYS-017 rules activation out.

## Amendment (2026-12-24, T14.30)

The downloads page is opened with the account; an access token still does
([ADR-0303](0303-pages-in-the-browser.md)). It lists the files for the system chosen in the person's settings first.

The update check goes through the network settings ([ADR-0322](0322-the-program-and-the-online-services.md)) too.
