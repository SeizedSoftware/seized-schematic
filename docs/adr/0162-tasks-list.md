# ADR-0162: The tasks list

**Status:** accepted (2026-11-24) · **Spec:** HWS-037 (framework), HWS-038 (geometry and routing tasks, T10.54),
HWS-039, HWS-040 (connection, length, grouping and library tasks, T10.55) · **Builds on:** ADR-0070 (check runs),
ADR-0156 (harness paths and routing)

## Context

A harness 3D document (workspace, workdesk, cablespace) has a Tasks panel. It checks the document and lists what
needs attention:
* a bend tighter than a wire allows;
* an empty bundle;
* a wire routed through nothing.

Some tasks resolve themselves on request. An incorrect twist is deleted; an empty bundle is removed. Others need the
user, such as moving a path off a collision, and some cannot be resolved at all. *Resolve selected* is offered only
when every selected task resolves without the user. The user adds tasks of their own, which stay until deleted and
are struck through once resolved. Filters say which task types the list shows. Named filter configurations are kept
with the document and exchanged as files.

The schematic side has check runs (ADR-0070): rules registered by message number, findings stored as messages, an
offline run as one undoable step, and check schemes that categorize messages and pick which run. The tasks list
shares the run-and-store shape, but differs in four ways:
* its scope is one 3D document, not the project;
* its entries carry resolvers;
* it has user tasks;
* it is configured by filters per document, not by project-wide schemes.

## Decision

* **A task type is a value of `harness_tasks::TaskType`.** Each one has:
  * a key and an English label;
  * a resolution kind: `Automatic` (resolved by changes alone), `Interactive` (needs the user: the panel selects the
    object and says what to do) or `None` (manual work only);
  * a check `fn(&Document, document) -> Vec<Found>`;
  * for automatic ones, a resolver `fn(&Document, document, &Task) -> Result<Vec<Change>, String>`.

  The types form one registry (`harness_tasks::types()`). Each check lives in the module that owns its data and
  returns `Found { object, args }`; the registry entry ties it to its text. This is ADR-0070's "modules compute,
  rules report" split.
* **Tasks are stored objects** of class `harness_task` under the document. Each holds:
  * its type key;
  * the object it concerns;
  * the text arguments;
  * whether it is a user task, and a user task's text;
  * whether it is resolved.

  The text is not stored: it is the type's label rendered with the arguments when shown.
* **Task processing** removes the document's checked tasks and stores what every type finds now, as one undoable
  step returning changes, like every other edit. User tasks stay. It runs on demand from the panel. Running it when
  a document is saved is the app's to do, through the same function.
* **Resolve** applies a task's resolver and removes the task, in one step.
  * *Resolve all* resolves every listed automatic task. It skips the rest, and each distinct error is reported once.
  * *Resolve selected* is enabled only when every selected task is automatic: a mix with interactive, plugin,
    prototype or manual tasks disables it.
  * A user task is resolved by marking it so. It stays, greyed and struck through.
* **Filters** are named sets of task type keys, stored as JSON on the document together with the active one. The
  task manager adds, edits and deletes them, and exports and imports them as a `.sstf` JSON file. With no filter
  active, every type shows.
* **Geometry and routing checks (T10.54):**
  * bending radii of paths against their parts' minimum bending radius;
  * diameter limits of trays (overflow), ducts and protections;
  * disconnected surface protections;
  * empty bundles;
  * non-routed wires;
  * collisions of paths with placed parts' boxes;
  * twists of fewer than two wires;
  * empty trays and ducts;
  * electrical classes between organizers and their content;
  * separation codes among the content of a bundle.

  T10.55's connection, length, grouping and library tasks register in the same registry.

## Alternatives considered

* **Tasks as ADR-0070 messages with a message class per task type.** This would reuse the stored messages and the
  scheme machinery. But check schemes are project-wide and categorize, while task filters are per document and only
  show or hide. Messages carry no resolver, and user tasks have no place among them. Bending ADR-0070's engine to
  hold all of that would change the schematic checks for the harness's sake. The two stay separate and share the
  shape: a registry, a run as one step, stored entries, and texts rendered with arguments.
* **Tasks computed on every frame, not stored.** This would need no processing step. But user tasks must be stored
  anyway, and the spec processes on request; a list that changes under the cursor while the user resolves it is
  worse.

## Consequences

* A new check is one registry entry and one function in its module. It needs no new dialog.
* Resolve selected follows from the registry alone. It never offers something it would then have to refuse.
* Filters and user tasks travel with the document. Their export file is plain JSON.

## Amendment (T14.23, 2026-12-24)

* **A panel of its own**, docked on the right, instead of a section of the document panel.
* **Checks see more than the document.** `Context` also has the open library and the hash of a file, for newer parts and
  changed 3D model files. Both may be missing; the checks then find nothing.
* **The program's words in a task are kept in English and translated when shown** (`Said`), like the labels. Names and
  numbers are not touched.
* **Cable units are checked with every change** of a harness document, in the same undo step. A project is stored with
  every change, so this is "on every save". Everything else waits for processing.
* **A collision is measured on the triangles of a part**, with the path as thick as it is. The parts at the ends of a
  bundle's wires count only where the bundle's middle enters them: a bundle ends right before its connectors.
* **"Several versions of one part"** can only mean its variants. The project stores one copy of each variant, so two
  versions of the same variant cannot be in it.
* **A main segment is missing only when every segment is in a loop.** The order of preference picks among several, and
  falls back to any usable one, so it never decides whether there is one.
* **Plugins add checks** by the manifest key `tasks`. Their findings are listed and are never resolved by the program.
