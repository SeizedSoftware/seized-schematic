# ADR-0084: System message log

**Status:** accepted (2026-11-14) · **Spec:** RPT-014, RPT-005 (checks that could not run), PDAT-032 (refused import
rows) · **Builds on:** ADR-0070 (check runs), the in-memory system messages of UI-012

## Context

The app already reported runtime errors through `AppState::report_error`: a list for the session, the
status-bar icon until they have been viewed, and the optional notice. RPT-014 wants more:
* messages that outlive the session;
* a number (module and sequence) and a severity on each message;
* sessions as nodes, with messages nested under messages;
* other log files opened to read, CSV export, and a converter that works without the program;
* rotation at 30 MB.

## Decision

* **A SQLite file per workstation** (`seized_store::system_log`). It lives in the station's system message folder
  (`station.messages_dir`), which is read when the log is first used, so a changed path takes effect after a
  restart.
  * Table `session`: process, editor and workstation, written once per run.
  * Table `entry`: session, optional parent, number (module × 1000 + sequence), severity
    (note/warning/error/fatal), time and text.
  * When the file has outgrown 30 MB at startup, it becomes the backup (`.bak.db`); the previous backup is
    deleted and a fresh file begins.
* **Logging goes through `report_error`, unchanged for its callers.** It records an application error in the log
  and keeps the session list, so the status-bar icon and the notice behave as before.
  * `AppState::log_message` is the general entry point. It opens the log on first use, and when the log cannot
    be opened it records nothing (the message still shows).
  * The modules are the application, the check run, imports and parts.
* **Who reports what.**
  * A check rule that panics is skipped. `check::run` names it in `Ran::failed` and the others still run; the
    app logs each failed rule (RPT-005).
  * A bill-of-materials import logs one warning for the file, with each refused row as a child message
    (PDAT-032).
* **The viewer** is a section of the System messages window, also opened from the parts editor's Extras menu.
  * Each session is a node, with messages nested by parent; the full text of the selected message shows beneath.
  * It shows the current session, or all sessions on request.
  * It can open another log file read-only, and export CSV.
* **The standalone converter.** `/LogToCsv:<file>` converts a log to CSV beside it and opens the CSV with the
  system's associated application, without starting the main window.

## Consequences

* The session list (`AppState::errors`) and the log hold the same application errors. The list is the
  session's quick view and what `/Auto` prints; the log is the record.
