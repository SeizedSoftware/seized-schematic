# ADR-0310: Crash reports

**Status:** accepted (2026-12-23) · **Spec:** SYS-004, ECU-070 (T14.33) · **Builds on:** ADR-0001 (projects are saved
on every change), ADR-0182 (the configuration folder)

## Context

A panic closed the window without a word, on Windows without even a console to print to. What the user saw was lost,
and at the next start the session came back on the page that may have caused it.

## Decision

* **The panic hook writes the report**, `crashes/<run>.txt` in the configuration folder: version, system, whether the
  session is remote, thread, message and place, the last 25 actions by id, and the backtrace. Not after unwinding: a
  panic that crosses a window system callback aborts the process before anything catches it. Action parameters are left
  out, since they hold project data and a report is made to be passed on.
* **A locked marker tells crashes from running programs.** Each run holds the lock of `crashes/<run>.run` and removes it
  when it ends in order. A marker that can be locked is of a run that did not. A process number would not do: the
  system gives it out again.
* **A panic the program catches is no crash.** It writes a report as well (the hook cannot know), which the ordered end
  removes together with the marker.
* **The next start tells, and does not reopen the project by itself.** The window names the report and offers to reopen
  the project or to pack a problem report, which now takes the crash reports along. A run that ended without a report
  (killed, a power failure, a driver) goes to the system messages only: a logout that stops the program looks the same.
* **The process ends.** The state a panic leaves in the middle of an edit is not trusted with more edits. The project
  needs no rescue: every committed step is in its database, and an unfinished one never reaches it.

## Alternatives considered

* **Catching panics per frame and going on.** Keeps the window, and lets a half-changed state be saved.
* **Restarting by itself.** Loops when the start is what crashes.
* **Sending reports.** Needs a service and consent. The archive goes through the user's own mail.

## Consequences

* Function names in a release build's backtrace need its symbol table: the release must not strip it.
* A full stack, a fault in a driver and running out of memory do not pass through the hook. They leave the marker only.
* 20 reports are kept.
