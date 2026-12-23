# ADR-0263: The whole change of standard

**Status:** accepted (2026-12-23) · **Spec:** TRN-031…038 (T14.17) · **Amends:** ADR-0115 (change of standard)

## Context

ADR-0115 built the wizard with the choices that were at hand. It copied everything on a page, renamed plot frames without
copying their definition, checked symbols without looking at the direction of their connections, and offered one page
scheme for the structure. It also wrote the target's structure and plot frame into settings rows nobody reads: the project
settings are one TOML row, so the Structure step had no effect.

## Decision

* **The conversion works on the settings as values.** The store reads the source's settings row, the conversion changes
  it, and the target gets the result. The structure is applied to the copy of the document with the function that changes a
  project's own structure (ADR-0023), so device tags follow. Two pages that would get the same name refuse the run before
  anything is written.
* **The reporting range** (TRN-031) is the plot frame's rows and columns area: the sheet without its margin, scaled with
  the page. An element that does not reach into it is left out with everything below it; the system messages say how many.
* **A symbol replaces another only where the drawing stays connected** (TRN-035). Besides the function definition and the
  number of points, each point of the chosen variant must lie where the turned one lay and leave in the same direction.
  Pages turn about a centre that lies on the page's grid, so what was on the grid is on it again. A symbol that does not
  fit stays, with its library, and is named in the system messages.
* **Turning towards the other standard presets the libraries** (TRN-033). Each delivered library knows its twin in the
  other standard. The delivered schemes, both ways, are made from the same rules as *Suggest matching target symbols*, and
  lie as files in the folder *Assignment schemes* of the symbol libraries folder. Turning back takes a preset away again
  unless it was changed.
* **Definitions travel with the names** (TRN-034). A replacing plot frame, form or library comes from the master data
  folder or from any file, and is stored in the target. A form is replaced only by one of its type. Function definitions
  are listed but not exchanged: there is one library in every standard (ADR-0018).
* **The Structure and Numbering steps edit the target.** They show the dialogs of the project's own structure and online
  numbering, on values the wizard holds. The schemes of the basic project are offered beside the source's; one whose name
  is taken says where it comes from. A scheme made there is stored in the target, never in the source. *As in the source
  project* and *As in the basic project* take the whole of either.
* **Renumbering** (TRN-038) uses offline numbering with the online format of each device's group, because every device of
  the target exists already. A group that is not numbered online keeps its numbers.
* **After Finish** the connections are updated, the devices renumbered and the reports generated again. The target exists
  by then, so what fails there is a system message, not a failed run.

## Consequences

* The delivered IEC samples convert to NFPA with every connection in place and no message of the check run; a test does it
  for each of them.
* The single-line library is delivered once and has no NFPA twin: its symbols turn with the page and stay IEC symbols.
* "One language (variable)" and the other translation settings are project settings like any other and go into the target
  unchanged.
* A library whose symbols have another size than their twins cannot be converted automatically. TRN-035 asks for the same
  size, and moving the neighbours of a symbol is work for a person.
