# ADR-0227: The server as a service

**Status:** accepted (2026-12-23) · **Spec:** ECA-007, ECA-052 (T14.5) · **Builds on:** ADR-0146 (the server),
ADR-0199 (job server)

## Context

`seized-server serve` ran until its terminal closed, and a sample systemd unit was all there was. ECA-007 and ECA-052
expect services that are installed, reinstalled for an upgrade, and run side by side in several versions.

## Decision

* **The program installs itself**: `seized-server service install --data DIR [--name NAME] [--user USER] [serve options]`
  and `service uninstall [--name NAME]`, the same on every system: a systemd unit, a launchd job, or a Windows service.
  Packages install no service, since they cannot know the data directory, and most installations need none.
* **A name in use is refused.** An upgrade is `service uninstall`, the new package, `service install` with the same
  options: Windows cannot replace a running program anyway, and nobody overwrites another version's service by accident.
  The data directory is never touched. Names make versions coexist.
* **It runs with few rights.** On Linux and macOS as the owner of the data directory; when that is root, installing is
  refused unless `--user` names the account. On Windows as the service's own virtual account (`NT SERVICE\NAME`), which
  gets rights to the data directory only.
* **On Windows the program is a service itself** (`windows-service`), started by `service run`; a wrapper program would be
  one more thing to ship and sign.

## Consequences

* On Windows the account must be able to read the program: install with `/ALLUSERS`, not into a user's profile.
* A service is removed before the product is uninstalled; the packages do not look for services.
* Still plain HTTP on loopback by default; HTTPS stays the reverse proxy's.
