# ADR-0016: Printing through PDF and the system spooler

**Status:** accepted (2026-11-05) · **Spec:** PAGE-053..056, PAGE-010, PAGE-051

## Context
Printing (PAGE-053) goes through the operating system's printer drivers: choose an installed printer, copies,
collation, reverse order, print to file, a preview that matches the output, scaling to the paper or exact 1:1 with
adjustment factors, margins, black and white. External document pages and documents linked from pages print as
separate jobs after the pages (PAGE-056). egui has no printing; drawing pages per platform printing API (GDI on
Windows, Core Graphics on macOS, cairo/GTK on Linux) would mean a fourth drawing backend per platform.

## Decision
* **A print job is a PDF**, written by the PDF surface (ADR-0015) with the print layout: paper format, margins,
  fitted (keeping the aspect ratio or stretched) or exact with factors and a position, clipped to the printable area,
  black and white or colour. The preview draws the same pages with the raster surface on the same placement, so
  preview and output agree.
* **The job goes to the system spooler**, behind a `Spooler` trait: CUPS on Linux and macOS (`lpstat` lists the
  printers, `lp` prints with copies and collation), Windows through PowerShell (`Get-Printer`, and the shell's
  `PrintTo` verb, which needs a program registered for PDF files). Reverse order is done by OpenPlan, not the
  driver. "Print to file" writes the job's PDF.
* **External and attached documents are handed to the spooler as they are**, each as its own job after the pages.
* **The date a page was last printed is a page property** (`print_date`), written by the system after printing, so
  "changed pages only" compares it with the page's modification date.

## Alternatives
* *Platform printing APIs:* exact driver features (trays, duplex) but three more drawing backends to keep in step.
* *Rendering pages to bitmaps for the driver:* simple, but large jobs and blurred lines and text.

## Consequences
* Printer properties (tray, duplex) are the driver's: OpenPlan does not show the driver's own dialog.
* On Windows, printing needs a PDF program that registers the print verb; without one the job fails with a message.
