# Releasing Seized Schematic

How packages are built, tested and published. Decisions: [ADR-0226](adr/0226-packages-and-releases.md) (packages and
workflow), [ADR-0228](adr/0228-release-list-and-updates.md) (release list and compatibility table).

## A release

1. Set the version in `Cargo.toml` (`[workspace.package]`) and give it a section in [`CHANGELOG.md`](../CHANGELOG.md):
   that text is what users see in the download manager.
2. For a new series (major.minor), add it to `releases` in
   [`compatibility.toml`](../crates/seized-core/defs/compatibility.toml). The oldest served series drops out by itself
   (parts data services answer the three newest).
3. Try it: put the label `dry-run/all` on the pull request, or after the merge
   `git tag dry-run/all-1 && git push origin dry-run/all-1`. The workflow
   [`release.yml`](../.github/workflows/release.yml) builds every package, installs each on clean machines, opens a
   sample project, runs the server as a service and uninstalls. With `linux`, `windows` or `macos` for `all` it does
   one system.
4. Enter what the run tested in the compatibility table (`tested`), below.
5. Tag it: `git tag v1.2.3 && git push origin v1.2.3`. The tag must match the version, and there must be a `LICENSE`.
   The run ends with a **draft** release on GitHub holding the packages, `SHA256SUMS`, `releases.json` and the
   compatibility table.
6. Read the draft and publish it. Then put its files on the website below
   `https://seizedsoftware.com/downloads/seized-schematic/`, where the update check looks.

Delete dry-run tags when they have served.

## Signing

Without these repository secrets the signing steps are skipped, and the run says so in a warning. Windows then shows
"unknown publisher" (SmartScreen), and macOS refuses the program until the user allows it under *Privacy & Security*.

| Secret | Content |
|---|---|
| `AZURE_CLIENT_ID`, `AZURE_TENANT_ID`, `AZURE_SUBSCRIPTION_ID` | The Azure application the workflow signs in as (federated credential for this repository, no password) |
| `AZURE_SIGNING_ENDPOINT`, `AZURE_SIGNING_ACCOUNT`, `AZURE_SIGNING_PROFILE` | The Azure Artifact Signing account and certificate profile |
| `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD` | The "Developer ID Application" certificate with its key, as base64 of the `.p12` |
| `APPLE_SIGNING_IDENTITY` | Its name: `Developer ID Application: … (TEAMID)` |
| `APPLE_API_KEY`, `APPLE_API_KEY_ID`, `APPLE_API_ISSUER` | The App Store Connect key (`.p8` text) for notarizing |

## The compatibility table

`compatibility.toml` is built into the program, shipped in every package and attached to the release. Rules:

* `tested` names a series only where the release workflow installed and ran it on that build, or a person did.
* A new system release that nobody has tested gets a row with `state = "not-approved"`; one its vendor no longer
  supports stays with `state = "ended"`.
* A known problem of a build is an entry of `[issues]`, named by every row it concerns; its text is shown at the first
  start on such a computer and needs a line in `crates/seized-schematic/i18n/de/general.toml`.

## Building packages by hand

```
cargo install --locked cargo-about@0.9.3 --features cli
mkdir -p target/packaging
cargo about generate --locked --fail --workspace -c packaging/about.toml packaging/about.hbs \
    -o target/packaging/THIRD-PARTY-LICENSES.html
cargo build --release --locked -p seized-schematic -p seized-schematic-cli -p seized-server --bins

packaging/linux/build.sh 0.1.0 target/release dist                   # needs dpkg-dev and rpm
MACOSX_DEPLOYMENT_TARGET=13.0 packaging/macos/build.sh 0.1.0 target/release dist
packaging/stage.sh target/release target/packaging/payload .exe      # Windows, in Git Bash; then Inno Setup 6:
iscc /DVersion=0.1.0 /DPayload=%CD%\target\packaging\payload /O%CD%\dist packaging\windows\seized-schematic.iss
```

Never strip the programs: a crash report's backtrace takes the names of functions from their symbol tables. Cargo's
release profile leaves those in, and on Windows writes them to the `.pdb` files the setup installs beside the programs.

A licence `cargo about` stops at is a new one: read it, then add it to `packaging/about.toml`. The icon is drawn in
`packaging/icons/seized-schematic.svg`; `packaging/icons/render.py` makes the other formats from it.

## The release list

`releases.json` names releases, tools and add-ons (fields: `crates/seized-core/src/releases.rs`). The workflow adds each
release to the list of the last published one; tools and add-ons are entered by hand. An address may be relative to the
list's. A company can serve its own copy: from any web server, or from `seized-server` ([deployment.md](deployment.md)).
