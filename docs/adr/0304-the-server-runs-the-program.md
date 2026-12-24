# ADR-0304: The server runs the command line program

**Status:** accepted (2026-12-24) · **Spec:** CLD-030, CLD-033, CLD-074 (T14.31) · **Amends:** ADR-0147, ADR-0148

## Context

A project published from the browser has to be drawn. Everything that draws is in the desktop program's crate, which
the server does not link: it brings the window toolkit, fonts and the 3D code. What is drawn comes from anybody who may
upload, and drawing a large project takes minutes and as much memory as the project is large.

## Decision

**The server starts `seized-schematic-cli`** (`viewer-form <backup> <file>`), which the packages install beside it, or
the one `--program` names. The project is restored into a folder of its own and drawn by the same code as in the
desktop. The result goes the way the desktop's does and becomes the next version in the viewer.

**The program is given nothing it does not need**: an empty environment with the few variables a program starts with, a
home folder of its own, no input. The folder is removed afterwards. One run at a time, at most 30 minutes, and at most
20 waiting.

**The request is answered at once**; the page asks how far it is. That is kept in memory: work a restart interrupts is
asked for again.

**Without the program** a server works as before, and says so where somebody publishes.

**Documents and images are unpacked by the server** (CLD-030), for uploads from the browser and from the desktop alike.
It reads them out of the backup, which needs no drawing. A path in the backup that this program never writes is left
out.

## Alternatives considered

* **Linking the desktop's crate into the server.** The server would be several times as large, need the graphics
  libraries to start, and a fault in a project would end it for everyone.
* **Drawing in the browser.** The drawing code would have to run there too, with the project's fonts and symbols.
* **A queue in the database.** It outlives a restart, but whoever publishes is waiting at the page anyway.

## Consequences

* The process runs with the server's rights on the computer. An operator who wants more separation runs the server as a
  service user of its own, as `docs/deployment.md` describes.
* A container with the server alone publishes from the desktop only.
