# ADR-0201: Reading the model

**Status:** accepted (2026-12-02) · **Spec:** MCP-004 (T13.5) · **Builds on:** ADR-0194 (the MCP server), ADR-0195
(the tool surface)

## Context

An agent has to understand the project before it changes it: which pages there are, what is placed on them, and what
every object's properties hold, as data it can compute with rather than display text. Projects reach tens of thousands
of objects, so nothing may return everything at once.

## Decision

* **Resources with stable URIs**, read with `resources/read` and offered as templates by `resources/templates/list`:
  `seized://project` (name, pages, the object count per class, the symbol and harness libraries in use),
  `seized://page/{id}` (the page and its placed objects: id, class, label), `seized://object/{id}` (every property)
  and `seized://class/{name}` (the property schema). An object's URI holds its id, which lives as long as the object.
  The spec's `seized://project/object/<id>` is shortened to `seized://object/<id>`: there is one open project per
  server, so the project segment names nothing.
* **Typed values beside their text.** Every property comes as `{key, label, type, text, value, read_only}`: `text` is
  what the property grid shows, `value` is JSON: quantities as `{value, unit}` in the base unit of their dimension,
  coordinates and geometry in millimetres, references as `{ref: <id>}`, the rest as JSON scalars. The class schema gives the type,
  the unit, the allowed values and the read-only flag of each property.
* **One query tool, `objects.query`** (profile `read`): objects of a class, on a page, whose properties match every
  `where` entry (`equals` or `contains` on the display text), functions whose composed device tag is or ends in
  `device_tag` (tags are stored as blocks, so a text search cannot find them) and whose text holds `text`; `fields` picks the properties
  returned; `offset` and `limit` (default 100, at most 500) page through, and the answer carries `total` and
  `next_offset` (null on the last page). Its output schema is declared.
* **Reads go through the session's document**, so they see the agent's own uncommitted state the same way the user's
  views do, and need only the `read` profile.

## Alternatives considered

* **One resource per object listed by `resources/list`.** Ten thousand entries per listing; the templates name the
  shape once and the query tool finds the ids.
* **Typed values only.** Agents explaining a value to a person need the text the person sees; both are sent.
* **Filters as an expression language.** `equals` and `contains` cover the acceptance cases; an expression language
  belongs to the configurator's formulas, which T13.10 exposes.

## Consequences

* An agent can read any object without a tool per class, and the class schemas tell it what it may write.
* The configurator model and the parts in use are not resources yet; T13.10 brings the configurator.
