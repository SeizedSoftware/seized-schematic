# ADR-0272: Rights: where they are kept, who a user is, and what a revoked right looks like

**Status:** accepted (2026-12-23) · **Spec:** PART-040…043, NEWS-021, UI-045 (T14.20) · **Replaces in ADR-0117:**
disabled commands, rights databases anyone can move, typed directory groups

## Context

Under ADR-0117 anyone could point a workstation at another rights database and so become an administrator. A directory
group gave rights only through a list typed by hand. Revoked commands stayed visible, and a window without its right
opened as if it could be used.

## Decision

* **Only an administrator moves the rights database.** The location and the source of the local copy are hidden settings;
  the rights window changes them. Importing or resetting settings leaves them alone.
* **Central or local copy.** With a source, a workstation copies the central database at each start and says so when it
  cannot reach it, then works with the copy.
* **The user is who the operating system says.** Name and groups come from `id` and `getent`, `dscl` or PowerShell, each by
  its full path. The command line's user name changes the recorded name, never the rights. `DOMAIN\name` in the rights
  database means that domain's user; a bare name means the user of any.
* **Pickers instead of typing.** Users and groups are taken over from the operating system, accounts and teams from the
  data management server.
* **With server accounts, the server vouches.** A user is the account the server confirms for the stored connection. While
  the server is out of reach the account it confirmed last stays signed in.
* **A revoked command is not shown** in the ribbon, menus or Find command. Copy, cut, paste and delete stay visible,
  because their place is shared by things with different rights, and are refused when used. Running a revoked command from
  a script or the command line is refused with a message.
* **A window without its right is shown locked:** its contents can be read, not changed. The rights of windows are a list of
  their own beside commands and settings pages. A database from before has all windows allowed until an administrator
  edits it, so an update takes nothing away.
* **Rights management cannot lock everyone out.** Switching it on, or changing its mode, is refused unless an administrator
  can sign in with that mode. The command that connects to the server is always allowed.

## Alternatives considered

* **A list of the directory's users through LDAP.** It needs an address, a login and its own settings, while the operating
  system already answers for the domain the workstation belongs to.
* **Signing the rights database.** It would show a change made with other programs but not prevent it; the file system's
  rights do.

## Consequences

* The rights of the operating system stay above those of the program: who may write the rights file can replace it.
* The Windows and macOS lookups were written from their documentation. The CI runs their parsing, not a domain.
