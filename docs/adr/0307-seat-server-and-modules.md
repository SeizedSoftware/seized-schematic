# ADR-0307: Modules and the optional seat server

**Status:** accepted (2026-12-24) · **Spec:** SYS-018 to SYS-030, ECA-017, HWS-044, CLD-015, AUTO-009 (T14.32) ·
**Builds on:** ADR-0117, ADR-0200, ADR-0227, ADR-0301

## Context

SYS-017 `[core]` forbids activation, licence keys and hardware binding: the program works completely without any of
them. SYS-018 to SYS-034 describe an optional layer in which an organization says who uses which module, and shares a
number of seats. ECA-017, HWS-044 and CLD-015 asked for licensing in the words of the reference product.

## Decision

**SYS-017 holds.** Without a module policy and a seat server nothing is limited, nothing is asked and nothing is
written. ECA-017, HWS-044 and CLD-015 are amended to the optional seat server: there are no keys anywhere.

**An aid, no protection.** The program is open source, and whoever wants to can build it without this layer. So the
server takes a program's word for the user and the computer, and loans, requests and policies are plain, unsigned
files. What is protected is the administration: it has a password from the first moment, and passwords travel over HTTPS
or stay on the computer. The server looks up a user's groups itself. People its directory does not know get an account
of the seat server's own.

**The module catalogue is in the program** (`features::modules`): seven systems, the feature modules of ADR-0200 as
extensions, agents, and the languages. "Schematic design" is the base every bundle needs. A module names its commands
and which of them only look: without the module the latter stay, and its data in a project opens read-only.

**A service of its own**, `seized-server seats`, with its own data directory. The online services are for
organizations and accounts on the internet. A seat server stands in a company's network beside its directory, needs no
database, and has to go on when the online services are updated. One data directory has one server at a time.

**Three ports** at most: programs (8660), the standby server for the primary one (8661), reports (8662). All listen on
this computer only until an address is given.

**A seat is a user, a computer and a bundle.** A second program at the same seat takes no second one. A static bundle
takes the base at the start and another module when it is first needed. A variable bundle takes everything at once.

**"Not permitted" wins** when a user matches several entries of a bundle (SYS-021): who is named as an exception stays
one, whatever groups are added later.

**The standby server counts from what it was told.** The primary one sends its state at every heartbeat. The standby
server gives out seats only when the primary one has been silent for three heartbeats and does not answer the standby
server's own question either, so that a broken line between the two does not give out every seat twice. It may stand in
for 30 days after the last contact and for 7 days in all. After a day or longer it is locked for 24 hours once the
primary server is back (the specification leaves this time open). Loans made meanwhile are told to the primary server
until it confirms them.

**Losing the seat loses no work.** Projects are stored as they are changed. The program goes on for as long as the
server keeps the seat, then a window stands in front of everything until there is a seat again. Saving a configurator's
model and leaving the program stay possible.

**All in one edition.** The specification names tiers of the reference product. Here every seat server has rights,
standby server, log and reports.

## Consequences

* A seat server that is away for longer than the standby time stops the programs that depend on it, except those with
  a borrowed seat. An administrator can end this at any time by taking the server's name out of the settings.
* Who changes the clock of a computer with a borrowed seat keeps it longer.
* Commands ask the server when they first need a module. A server that does not answer holds that command for up to
  ten seconds.
* A new command of a system belongs into the catalogue, and a new way to change 3D or harness data without a command
  has to go through `need_module`.
* The way back to a server of an older version is closed: a newer version's data is refused.
