# ADR-0220: Plugin contributions

**Status:** accepted (2026-12-23) · **Spec:** API-002, API-003, UI-054, AUTO-014 *(menu items)* (T14.3) ·
**Builds on:** ADR-0096 (plugins), ADR-0070 (check runs), ADR-0092 (actions), ADR-0093 (scripting)

## Context

API-002 lets an add-in contribute actions, GUI items, verifications, interactions, messages and XML processors, and
handle or raise events. ADR-0096 delivered actions, menu items (run from the add-in manager), system messages and
the two events `startup` and `shutdown`. UI-054 asks for an Extensions tab and for a manager that keeps add-ons that
are not registered. AUTO-014 asks for a script's menu items in popup menus.

The spec names verifications, interactions and XML processors without defining their interface.

## Decision

**A contribution is a manifest entry that names an action.** The program calls the action with documented parameters
and reads documented results. No export and no host request is added, so the ABI's functions stay as they are.

* **Verifications** report through one rule, message 018101. Their findings enter `check::run` as `Run::contributed`,
  so limit, category, trade filter, class status and replacement of earlier messages are those of every other rule.
  * One number for all plugins: check schemes key their settings by number, and numbers chosen by plugins would
    collide. The consequence is that a scheme switches all plugin verifications together.
* **Interactions** are a list of prompts for points. One editor command, `Tool::Contributed`, serves them all and runs
  the action with the coordinates.
  * No callback per mouse move: a plugin draws no preview while the points are picked.
* **XML processors** transform the text of an XML file the program reads or writes. This is our reading of the spec's
  "XML processors" and "XML converters". The files are those of the parts import and export, the XML other programs
  exchange with this one.
* **Events.** The program raises `project_opened`, `project_closing` and `page_opened` too. The action `RaiseEvent`
  raises any other name. An event is dropped while its own handlers run, which ends loops.
* **The Extensions tab** is computed from what is loaded and never stored. *Customize ribbon* therefore does not list
  it, as UI-054 asks.
* **Script menu items** become actions `<script>.<function>`. The Extensions tab, the popup menu, shortcuts and
  ribbon customization then need nothing of their own for them.
* **The add-on list** (`user.addons.listed`) keeps each add-on with the version registered last. Automatic
  registration compares against it, so "new or newer" holds and an add-on the user unregistered stays so.

**The plugin API is version 2.** An older program would ignore the new manifest keys without a word. With the
version it refuses the plugin and names both versions. Plugins of version 1 load unchanged.

**Version 3 adds richer ribbon controls** (NEWS-028). An entry of `ribbon` may be `large`, and may carry `items`: with
an `action` of its own it is a split button, without one a drop-down button. An older program would have shown such an
entry as a plain button without its list, hence the version.

**A plugin's memory is limited** to 256 MB, and every pointer and length a plugin passes is checked against its
memory before anything is allocated. ADR-0096 limited run time only.

## Alternatives

* **Typed host functions per contribution.** They would make every addition an ABI change and gain only the JSON
  parsing of a call that runs once per check run or click.
* **Message numbers per plugin.** See above: they would need a registry of numbers across vendors.

## Consequences

* A verification, an interaction or a processor can be tested by running its action.
* Every page tab opened and every project opened or closed calls the handlers of the loaded plugins and scripts, on
  the program's thread.
