# ADR-0311: What a job server's worker may make the server do

**Status:** accepted (2026-12-23) · **Spec:** ECC-040, ECS-047 (T14.33) · **Amends:** ADR-0199

## Context

A worker reports the folder it filed a job into and the files in it to download. The server believed both: it served
`folder/file` to anyone knowing the job's id, without a token, and removed `folder` with everything in it when the job
was cleaned up. Every account could register as a worker, a guest too. So a guest's token was enough to read any file
the server process can read, `server.db` with every organization's data included, and to delete any folder it can
write. `tests/job_security.rs` shows both.

A worker also reports which definitions start without a token and the HTML of their status pages. The server shows that
HTML on the address its administration page is on, where the administrator's token is kept for the session.

## Decision

* **A worker's token is an administrator's.** Registering, taking, reporting progress, finishing and asking for stops
  are refused to every other role. A role of its own for workers belongs with the accounts (T14.30).
* **The operator names the result folders** (`--results`, any number). A download is served only when the job's folder,
  links resolved, lies below one of them and the file, links resolved, inside the job's folder. The clean-up removes a
  folder only under the same condition. The result folder itself is no job's.
* **None are named by default.** A server started without them runs jobs as before but offers no downloads and leaves
  the results where they are; its log names the option. `job-server` adds the `--success` and `--failed` folders of its
  own command line.
* **A definition's status page has an origin of its own.** It is sent with a `sandbox` content security policy, so its
  scripts run but read neither the administration page's token nor anything else of the server's origin. The built-in
  progress page has no scripts and needs none.

## Alternatives considered

* **Only the role check.** Then one administrator reads and deletes for all organizations of a server, and a leaked
  worker token gives away the computer.
* **Workers upload their results.** The server would need no access to the workers' folders at all. It changes the
  protocol and where results live; it is worth doing with the wider work on the job server (T14.27).

## Consequences

* Installations must add `--results` for what their definitions file outside `--success` and `--failed`, and give
  workers an administrator's token.
* Organizations sharing one server share its result folders: an administrator of one can name a job folder of another.
  Give organizations that must not see each other's results a server each.
* A status page that fetches from the server itself no longer can; images, styles and scripts it links still load, and
  the page reloads itself with a `refresh` as the built-in one does.

## Amendment (2026-12-24, T14.30)

* Workers have a role of their own, *Worker*, which only company organizations give (ADR-0301). A free organization,
  which anybody can make on an open server, runs no workers: a worker supplies web pages and names folders.
* A result folder belongs to one organization: `--results ORG=DIR`. A folder without a name counts while the server has
  one company organization, and for nobody once it has several. This ends the shared folders named above.
