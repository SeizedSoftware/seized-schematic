# ADR-0226: Packages, installers and the release workflow

**Status:** accepted (2026-12-23) · **Spec:** SYS-002, SYS-014, SYS-015, ECA-002, ECA-003, ECA-014, HLIB-001,
HLIB-002 (T14.5) · **Builds on:** ADR-0182 (startup file), ADR-0200 (deployment variants)

## Context

Until now the product was built from source. A person must be able to download, install, update and remove it on
Windows, macOS and Linux; an administrator must be able to install it unattended with the company's defaults
(ECA-014, HLIB-001). The licence and the signing certificates are not decided yet, so nothing may be published by
the machinery on its own.

## Decision

* **Every package holds the same folder**: the desktop program, the command-line tool, the server, the sample startup
  file, the compatibility table, the changelog and the third-party notices (`packaging/stage.sh`). There is one
  product and one version, `workspace.package.version`; the tag must name it.
* **Windows: Inno Setup.** Its own switches are the unattended parameters ECA-014 describes (`/SILENT`, `/VERYSILENT`,
  `/SAVEINF`, `/LOADINF`, `/DIR`, `/TYPE`, `/TASKS`, `/LANG`, `/LOG`), so there is little to build and nothing to
  invent. WiX/MSI was the alternative: a table database for the same result, whose one advantage, distribution by
  group policy, tools reach with `/VERYSILENT` too. The setup installs for the user without administrator rights;
  `/ALLUSERS` installs for the computer. Four parameters of ours give defaults (`/SETTINGS`, `/PROGRAMLANG`,
  `/PROJECTS`, `/TEMPLATES`); a wrong one fails the setup.
* **Series side by side.** Versions of one series (major.minor) replace each other in one folder; another series has
  its own identity and folder (ECA-002). On Linux the archive gives that; the .deb and .rpm replace.
* **The C runtime is linked in** on Windows, and Linux packages are built against the C library of Ubuntu 22.04, so
  there is no prerequisite to install first (SYS-014).
* **macOS: an application bundle in a disk image**, for Apple silicon. Without a certificate it has an ad-hoc
  signature. Intel is not built: it would double the most expensive runner minutes for machines Apple no longer sells.
* **Linux: .deb, .rpm and .tar.gz**, everything in `/opt/seized-schematic` with links on the `PATH`. No package
  scripts: the systems' own triggers refresh the icon and file type caches.
* **Default settings of an installation** lie in `seized-schematic.defaults.toml` beside the programs, below every
  other settings layer: what a user resets to. `seized-schematic-cli admin defaults` writes and checks the file, so the
  setup holds no knowledge of settings.
* **A tag builds, a person publishes.** `release.yml` builds each system's packages, installs them on clean machines,
  opens a sample project, runs the server as a service and removes everything. A `v*` tag then makes a *draft* release,
  and only when there is a LICENSE; a `dry-run/*` tag, or a label of that name on a pull request, stops before that. It runs on hosted runners, which are
  clean machines with administrator rights.
* **Signing is skipped where its secrets are missing**, with a warning on the run: Windows through Azure Artifact
  Signing, macOS with a Developer ID certificate and notarization.
* **The notices are generated** from the dependency tree (`cargo about`) with a list of accepted licences; a dependency
  under another licence stops the release until somebody has read it.

## Consequences

* The Windows program is a window program without a console. Started from one it writes to it, but the shell does not
  wait for it: scripts use `seized-schematic-cli`, or `start /wait`.
* A project opened in Finder arrives through the application's delegate. winit 0.30 owns that delegate and ignores the
  message, so the method is added to its class at start (`platform.rs`, the program's only `unsafe` code). A winit that
  passes the files on makes it superfluous.
* The uninstaller `unins000.exe` is made by the setup on the user's computer and is not signed.
