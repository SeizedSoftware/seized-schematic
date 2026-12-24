# ADR-0204: Checks and explanation for agents

**Status:** accepted (2026-12-02) · **Spec:** MCP-007 (T13.9) · **Builds on:** ADR-0070 (the check rules), ADR-0203
(checkpoints) · **Amended by:** ADR-0300 (fixes, positions, more explained)

## Context

An agent that changed a project should verify its work the way an engineer does, by running the project checks, and
should be able to tell the user why a value or a tag is what it is. The checks store their messages in the project;
those are the user's list, which an agent's runs must not overwrite.

## Decision

* **`checks.run`** runs the offline rules of the project's check scheme (`check::run_rules`, as the Check dialog does)
  over the whole project, given `pages`, or the pages the steps since a checkpoint touched (`since_checkpoint`: the
  pages of the changed objects then and now); `numbers` narrows it to some message numbers among those the scheme runs.
  The messages are read from the run's changes and **nothing is committed**: the user's stored messages stay as they
  were, and the tool needs only the `read` profile. Each message carries its number, category, text, the rule's help
  as its `advice`, the object, the device tag, the page, the position and **related objects**.
* **Findings name the other objects involved** (`Finding::related`, stored on messages as `check.related`): the
  duplicate device tag (015001) names every other main function carrying the tag, so the message names both devices.
  Other rules leave it empty until they need it.
* **`explain`** on a device: its device tag shown and full, the blocks it holds itself (the others come from its
  page's structure), its cross-reference text and the functions it refers to with their locations (`xref::targets`,
  `xref::location`), and the connections at its points with the far device. On a configurator value (`component`,
  `parameter`): its value, the formula giving it, the parameters the evaluation read with their values, and the
  evaluation tree, from the formula inspector's traced evaluation (`config_analysis::inspect`).

## Alternatives considered

* **Storing the agent's check messages.** The user would find their list replaced by an agent's run; the agent can
  ask the user to run the check, or call the registry's check action, when the messages should be kept.
* **A related-object list computed in the MCP layer for known rules.** It would duplicate each rule's knowledge; the
  rule that finds the condition knows what it involves.

## Consequences

* An agent can check exactly what it changed since a checkpoint and point at both sides of a conflict.
* Numbering, formula syntax, form UI documents and model validation came with ADR-0300.
