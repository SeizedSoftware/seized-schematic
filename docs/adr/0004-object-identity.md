# ADR-0004: Object identity

**Status:** accepted (2026-11-04)

## Decision
* Every persistent object (project, page, function, connection, identifier, layer, …) has an immutable `ObjectId`:
  a **UUID v7** (time-ordered, which keeps SQLite indexes local and makes creation order recoverable).
* Engineering identity (full page name, device tag, connection designation) is **ordinary, mutable property data**,
  validated for uniqueness by the domain rules (e.g. PAGE-002, PRJ-027). It is never used as a key.
* Cross-object references (page → plot frame, function → device, …) store `ObjectId`s.

## Consequences
* Renaming, renumbering and restructuring never break references. Copying between projects assigns fresh ids and
  remaps references.
