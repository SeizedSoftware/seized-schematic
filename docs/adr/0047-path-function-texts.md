# ADR-0047: Path function texts

**Status:** accepted (2026-11-10) · **Spec:** GED-058…060, GED-041, GED-042, GED-048, EDT-051 · **Builds on:**
ADR-0014 (plot frames), ADR-0019 (property arrangements), ADR-0045 (plot-frame locations)

## Context

A path function text is a free text in a schematic path that gives the components of that path their function text
when they have none of their own (GED-058). Every function has a manual function text and a read-only *automatic*
one: the manual text, else the path's. Which text a component takes depends on its kind and on the plot frame's
reporting direction (GED-059), and the spec lists the cases where the automatic text has to follow along: placing a
function from a navigator, returning it to the navigator, cutting and pasting it elsewhere, and moving or editing the
text.

## Decision

* **A flag on a text.** A text with `path_function_text` set is a path function text: an ordinary text in every
  other respect (content, translations, format, docking). Without a layer of its own it sits on the new standard layer
  106, *Graphic.Path function texts*, so clearing the flag in the text dialog moves it back to the text layer by itself
  (GED-060). Insert › Text › *Path function text* opens the text dialog with the box ticked; placing one is refused on
  pages without a multi-line or single-line representation.
* **The automatic function text is derived.** `function_text_automatic` (the catalog's read-only property of
  functions) is computed when read (`path_text::automatic`, through `derived::value`): the function text if it has
  one, else the path function text its kind finds on its page, line breaks removed in every language. Nothing is
  stored, so every case of GED-058 (placing, returning, cutting and pasting, moving or editing the text) is right
  without bookkeeping, and a property arrangement or a report can show it like any other property.
* **Search rules** (GED-059), only on logic pages (multi-line, single-line, overview). Paths are the plot frame's
  columns when it reports vertically, else its rows (`plot_frame::PlotFrame::vertical`):
  * *General functions:* a text whose insertion point is straight above or below the component's (beside it in a
    horizontally reporting frame). With the project setting *Extend path function text on the schematic path*, any
    text in the component's path, or in its field when the frame has rows and columns. The topmost (leftmost) wins.
  * *Terminals and pins:* up their path from the terminal, nearest first, then down; then the paths before it,
    nearest path first, each from the bottom up (from the right).
  * *Device and PLC connection points:* straight against the connection direction first, then along it, nearest
    first; the project setting *Path function text along the connection direction first* swaps the two. With nothing
    found, the function text (manual, else from its own path) of a function it is connected to.
  * *Terminal strip and plug definitions* keep their manual text; *cables and shields* until T4.20 too.
* **Placement** aligns the text with a component through quick snap to insertion points (GED-019), as for any text.

## Alternatives considered

* *Storing the automatic text and updating it:* every move, text edit, unplacement and paste would need to find the
  components affected and write them, as an undo step of its own; deriving costs a scan of one page's texts when the
  property is read, which only happens for shown properties and reports.
* *A class of its own for path function texts:* the spec makes them graphic texts with one extra box, and converting
  between the two would mean replacing the object (and its id).

## Consequences

* The automatic function text reads the page as it is, so it never goes stale; reports and numbering read it through
  the derived properties.
* Remainders: cables and shields through their definition points (T4.20), multi-level terminals per level (T4.14), PLC
  overview pages with channel symbols and the PLC option of extended adoption (T4.22), the function text connection,
  device tag and parts lists take (Phase 5).
