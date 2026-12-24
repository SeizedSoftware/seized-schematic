# ADR-0308: The seat server's usage log and reports

**Status:** accepted (2026-12-24) · **Spec:** SYS-031 to SYS-034 (T14.32) · **Builds on:** ADR-0307

## Context

An organization wants to know how many seats it needs. SYS-031 asks for a log a day with a limited life, SYS-032 for
reports by a definition the administrator writes, SYS-034 for reports without anybody at the screen.

## Decision

**A file of JSON lines a day** (UTC), only for days on which something happened. A day begins with how things stood, so
that "action_complete" can list what nobody used, and so that a day can be read without the ones before. The files are the
server's own: their format may change with its version.

**Reports are made where they are asked for.** The server and the reporting service only give out the log of a period.
The definition, the time zone and the folder belong to the person who wants the report, and a definition with a folder
in it could otherwise write anywhere on the server.

**The reporting service is a process of its own** that reads the same data directory. Stopping it leaves the seats
alone. It asks for the administrator's password, because the log holds people's names.

**The definition keeps the specification's elements** (`logfile`, `head`, `list`, `summary`, `defaultsummary`), its
separators, encodings and time formats. `{from:%Y%m%d}` and its like are the macros. The dongle's and the licence's serial
number are empty: there are none.

**A list stays a list.** Lists and summaries in one definition are refused with "The output definition contains
different reports", as SYS-032 says.

**Fields are data.** A field that a spreadsheet would run as a formula gets an apostrophe in front, because user and
computer names come from other computers.

## Consequences

* The log holds who worked when, on which computer. In many countries this needs an agreement with the staff. It is kept
  for 30 days unless the administrator chooses otherwise.
