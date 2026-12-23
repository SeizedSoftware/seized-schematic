# ADR-0089: Project options

**Status:** accepted (2026-11-17) · **Spec:** MAC-026…029 (navigator and report: MAC-030, MAC-031, T6.12) ·
**Builds on:** ADR-0004 (objects), ADR-0088 (placeholder objects)

## Context

One master project often describes several machine variants: with or without a second conveyor, a 400 V or a 480 V
supply. Project options switch those parts on and off as groups. A switched-off part is still in the project but
leaves the schematic, the connections, the reports and the bill of materials. Data must never be lost by switching:
positions, DTs and numbering stay as they are, and switching back restores the variant exactly.

## Decision

* **Stored objects.** Three classes under the project root:
  * a *project options group* (`project_option_group`): name and multilingual description;
  * a *project option* (`project_option`): name, multilingual description, its group (by id, empty for none) and
    whether it is on;
  * a *section* (`project_option_section`): name, multilingual description, its option, its kind (pages or objects)
    and its members, the ids of pages, or of placed page elements, unplaced functions and unplaced connections.

  Groups, options and sections reference each other by id rather than by parentage, so moving a section to another
  option or an option to another group is one property change.
* **Exclusive groups.** Switching an option on switches every other option of its group off, in the same step.
  Options without a group switch alone; all options may be off.
* **Switching off is a filter, not a move.** [`options::Hidden`] is computed from the document: the members of the
  sections of switched-off options, and everything whose page is such a member. The derived views ask it, at the
  lowest point they share:
  * drawing: the page's elements (`graphics::elements` and the scene built from them);
  * connections: the page's connection points (`connection::page_points`) and the unplaced connections;
  * devices: `function::devices`, so the bill of materials, the parts lists and the device tree lose them;
  * reports: the records whose object is hidden are dropped after they are made;
  * search: hidden objects are found only when the search location asks for hidden project options;
  * checks: `CheckContext::in_scope`;
  * the page navigator and page lists shown to the user: hidden pages are left out.

  Everything else (numbering, copying, storing, the property tables of a hidden object reached by id) sees the whole
  project. That is what keeps DTs and numbering stable across switching.
* **After switching** the connections of the whole project are derived again (MAC-026).
* **Transparency (MAC-029).** A project setting draws switched-off page elements lighter instead of hiding them. It
  only changes drawing: connections, reports and search treat them as hidden. Hidden pages and unplaced functions
  cannot be shown transparently.
* **Deleting.** Deleting a group deletes its options; deleting an option deletes its sections. When a deleted
  section's option is off, its member objects are deleted with it; when it is on, they stay as ordinary objects
  (MAC-026).
* **Sections hold one kind.** A section of pages accepts only pages, a section of objects only page elements,
  unplaced functions and connections. Assigning the other kind is refused with a message. Assigning to a section
  with members asks whether to replace or extend them.
* **Cost.** `Hidden` is empty, and costs one class lookup, in a project without sections. With sections it parses
  the member lists of the switched-off options; measured costs decide whether it is cached per document revision.

## Consequences

* No object is moved or copied by switching, so undo, numbering and copies work unchanged.
* A view that enumerates objects without one of the shared helpers does not filter. New views must go through them;
  the tests of the AC (bill of materials, reports, connections) guard the main ones.
* The navigator of groups, options and sections and the project options overview report come with T6.12.
