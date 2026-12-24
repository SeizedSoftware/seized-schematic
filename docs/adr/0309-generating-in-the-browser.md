# ADR-0309: Generating a project in the browser

**Status:** accepted (2026-12-24) · **Spec:** BLD-001, BLD-005, BLD-006, BLD-023, BLD-024, BLD-026 (T14.31)

## Context

The project generator's users answer a questionnaire; its designers write libraries. The desktop program has both, with
libraries in a file and shared through a folder of data management. A user who only answers questions should not need
the program, but the questionnaire's rules, the plan and the drawing are the program's.

## Decision

**Libraries are shared as a whole.** A designer's program sends a ZIP archive: the library file with all versions, and
the macros and scripts those use. The server keeps one per organization and name. Users see published versions; the
archive, which holds the others too, is for designers. The program takes it from there as well, so the folder it used
before is gone.

**The server works the questionnaire out, the page keeps the answers.** Each change goes to the server with the answers
so far and comes back as the next answers and the form they give. Nothing about somebody's answers is stored; they live
in the browser's tab and can be saved as a file. The rules stay in `seized-core`, in one place.

**The command line program generates** (ADR-0304), into a new project, a new one from a basic project, or one in data
management. The caller needs a role that may upload there, asked before and after the run; when the project changed
meanwhile, nothing is stored.

**A library is somebody else's file.** It is checked when it is shared: the names of its files stay below the macro
folder, typicals do not hold themselves, and what a questionnaire may come to is limited, as are the answers. Script and
Layout Space Typicals are left to the desktop program: a script would run on the server with nobody watching. The page
says so before one begins.

**A token for one service stays with it.** Generating reaches data management with the same person's role there, but not
for an access token that was made for the generator alone.

## Alternatives considered

* **The rules in the page.** Quicker while typing, but a second implementation of formulas and conditions.
* **The answers on the server.** They could be shared, but need their own rights, versions and cleaning up. A saved
  file does it.
* **WebAssembly of the core.** One implementation without the round trip. The pages have no build step (ADR-0303), and
  libraries with unpublished versions would go to the browser.

## Consequences

* A questionnaire needs the server for each answer. For a library of common size that is some milliseconds.
* Libraries that lay in a folder of data management before are shared once more from the program.
