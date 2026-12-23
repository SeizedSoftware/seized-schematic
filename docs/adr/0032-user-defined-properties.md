# ADR-0032: User-defined properties

**Status:** accepted (2026-11-05) · **Spec:** EDT-054…058, EDT-048 (user-defined block properties)

## Context

Projects need properties of their own (EDT-054): a unique identifying name, a multilingual displayed name, the
object kinds it is assigned to, a field type, a display type (free input, lists, block property), a category, and
default list values. They must behave like built-in properties: edited in the property panel, validated on every
write, listed, filtered and shown in block formats. Deleting is two-staged (EDT-058): mark "do not use anymore",
then remove once nothing uses them.

Every write is validated against the session's `PropertyRegistry`: the key must exist for the class and the value
must fit its type. The spec catalogue already has a `user_defined_property` class with most of the fields. It
lacks the unit group, write protection and the "block format at the object rewritable" flag.

## Decision

* **A property is an object** of class `user_defined_property` under the project. It is stored, undone and
  synchronised like any other object. Its identifying name is the property key. The catalogue's missing fields
  are hand-written definitions.
* **The session's registry is derived.** `Session` keeps its base registry. The registry it validates against is
  the base plus one definition per property in use, on each assigned class (`user_properties::registry`). It is
  rebuilt after any change that inserts, changes or removes such an object, so undo and redo keep the two
  consistent. Opening a project builds it the same way.
* **Field type → value type:** text and value with unit → text; multilingual text → multilingual text; integer,
  decimal and yes/no → the same; a date → a date-time (its midnight, UTC), typed `YYYY-MM-DD`. A value with unit
  stays text, as the spec says it behaves like monolingual text.
* **Display type → editor:**
  * Selection list → `Editor::Choice`.
  * Free input with list and self-extending list → the new `Editor::Suggest`, a text field beside a menu of the
    values. A self-extending list adds a newly typed value to the property.
  * On/off and true/false → a choice of named yes/no values.
  * A date → the new `Editor::Date`.
* **Write-protected and block-property ones are read-only** in dialogs; the system writer (imports, scripts) may
  still set the former.
* **User-defined block properties are derived values** (ADR-0031): `derived::value` evaluates the property's block
  format. With "block format at the object rewritable", the object's own format in the twin property
  `<name>:local_format` wins. A colon cannot occur in identifying names, so the twin never clashes with a name.
  `derived::Context` takes the project's registry, so lists and names of user-defined properties are known there.
* **"Do not use anymore" takes the definition out of the registry.** The property disappears from every list,
  panel and filter, and objects keep their values. Removing a value needs no definition, so the system can still
  clear those values. Removing the marked properties leaves those still in use (with their usage) until their
  values are gone. Purging clears the values first, then removes the properties.
* **Name rules (EDT-057):** letters, digits and `.-_&`; at least one dot, none first or last, no empty level; not
  starting with the vendor name (OpenPlan); unique ignoring case. The identifying name, the assignments and the
  field type are fixed once the property exists.
* **Exchange** is an XML file (`seized_store::user_property_xml`) without the do-not-use ones. Import skips
  names the project has and invalid ones, and names them.

## Consequences

* Rebuilding the registry clones the base registry, thousands of definitions. This happens only on changes to
  user-defined properties, not on value edits, so it is not on any hot path.
* Assignments: the project, pages, functions, interruption points, and connections (T4.27). A connection
  assignment puts the property on connections and on connection and potential definition points
  (`user_properties::classes`); there are no separate net definition points in this model. Parts (Phase 5) and
  segments (Phase 7) join with those objects. Parts-database properties need parts management.
* Translation of displayed names and values follows the translation settings of Phase 6. Until then the displayed
  name is edited in the dialog language.

## Amendment (T5.3, 2026-11-13): properties of the parts database

* **Assignment "part"** (`user_properties::PART`) exists only in a parts database and stands alone: a part
  property cannot also be assigned to project objects, and it cannot be a block property. With "also valid for
  part references" the registry also defines it on `part_reference`. A part reference row shows the stored part's
  value (`part_reference::part_key` maps a key without the `part_ref.` prefix to itself; every built-in reference
  key carries that prefix).
* **A part *has* a property when it holds a value** of it. Assigning a scheme, a single property or a global
  assignment adds the missing ones and never overwrites a value (`part_properties::assign`).
* **Property schemes are the user's** (scheme group `parts.user_property_schemes`): property name → value, plus
  `assign_automatically`, a key without a dot, so it never clashes with a property name.
* **Projects get read-only copies.** Storing parts in a project (`part_reference::store_parts`) copies the
  definitions of the part properties they hold, marked `from_parts_database`. `update` refuses those copies; the
  dialog shows them read-only.
* **A unit that inserts properties is validated against them.** The session builds a registry from the existing
  and the inserted property objects for that unit (`inserted_user_properties`), so a property and its first values
  are one undoable step. This covers migrating free properties and storing parts with their definitions. It is
  built only when a unit inserts a property, so ordinary edits are unaffected.
* **Free properties are migrated, not converted in place.** Each legacy free property (displayed name and unit,
  per slot) is moved to a new or existing part property, with its value converted to the field type. Values that
  do not convert are reported. The free property stays until deleted.
