# Configurator: Scripting Reference and Job Definitions

## Overview
The Seized Schematic configurator generates engineering projects from a rule- and formula-driven model. This area specifies two programmatic extension surfaces of the configurator. First, the in-model scripting API: a Java/Groovy-style scripting layer in which model authors read and write parameters, navigate and modify the object structure (placeholders, extension points, instances), and talk to the project environment. Second, the job definition format: XML files that tell a headless worker which actions to run, triggered by an incoming file or by a web request, so that projects and output files can be produced unattended. Both surfaces operate on the same configurator object model and formula language, which are described in other areas of the specification.

## Concepts and data model

| Concept | Meaning |
|---|---|
| Engineering object (EO) | Base type of every object in the configurator model. Is either a class (library definition) or an instance (project element). |
| Unit of work | Edit session that loads objects and buffers every change. Changes become visible to the rest of the application only when saved; unsaved changes can be thrown away. It behaves like a sandbox. |
| Mechatronic component (mc) | A project element or library class that can carry parameters, child components, placeholders and extension points. |
| Mechatronic root (mroot) | Top node of the mechatronic structure of one project; can act as an instantiation target. |
| Discipline root (droot) | Top node of one discipline (for example the electrical discipline) of a project. |
| Placeholder | A named slot on a component that accepts instances of a restricted type (a class or interface). Instances are placed by hand or by script. |
| Extension point | A special placeholder whose content is computed by the model rules. Instances placed on it are "extension-placed". |
| Instance placed on placeholder | An instance sitting on a placeholder or extension point rather than being contained directly; only these may be deleted individually from the structure. |
| Absolute name | Dot-separated path identifying a project, library, component or placeholder, for example `Project.Mechatronic.Station.Unit`. |
| Parameter | Named value on a component. Holds either a literal value or a formula; has a stored form and a calculated value. |
| Formula | Expression in the configurator formula language, evaluated in the context of a component (`this`, `mc`, `mroot`, `$Param` access, `absRef`, `ref`, `type`, list operations such as `sortedBy`). |
| Instantiation context | Reusable cache object bound to one instantiation target that speeds up repeated instantiations. |
| User message collector | Message log channel that scripts write info and error entries to; the entries are shown in the message log and can mark an action as failed. |
| Action / command | Named, executable unit defined in the model (identified by absolute name) that takes an argument list. Scripts implement them; job definitions call them. |
| Job definition | XML document describing one job: model file, trigger, folders, notification, mutexes, ordered actions. |
| Job | One concrete execution of a job definition, with a unique id, a unique name, a status, a log and result files. |
| Worker | Process that executes jobs. |
| Job service | Server component that accepts triggers, queues jobs, assigns them to workers, and exposes status and downloads over HTTP. |
| Trigger | Mechanism that creates a job: a file arriving in an incoming folder (file trigger) or an HTTP request (web service trigger). |
| Repository folder | Optional configured base folder against which relative paths in job definitions are resolved. |

Shared rules:
- Anything that changes the model through a script is only persisted when the unit of work is saved. Methods that mutate (delete, instantiate, copy, move, reorder, sort, set value, remove/update extensions) do not themselves save.
- Method names for navigation mirror the formula-language navigation members: prefix `get`, capitalise the first letter (for example formula member `mos` becomes `getMos()`).
- Methods taking a placeholder accept either its name (string) or a placeholder object; methods taking a type accept either an absolute type name (string) or a type object.
- Errors in model formulas surface in scripts as an evaluation exception; unknown placeholder, no matching placeholder, placeholder not matching, multiple possible classes and no instantiable class are separate typed failures (see the instantiate requirement).

## Requirements

### ECS-001 Script language and string interpolation rules `[later]`
**Shall:** Seized Schematic shall execute configurator scripts in a Java-compatible scripting language and apply different interpolation behaviour to single-quoted and double-quoted strings that contain a dollar sign.
**Details:**
- Scripts are written in a Java-style syntax executed by a Groovy-class interpreter.
- A double-quoted string containing `$name` is a template: the property or variable after the dollar sign is resolved at run time and its value is inserted (the same way parameter access works in formulas). The result is a string holding the resolved value.
- A single-quoted string is taken literally: a dollar sign stays a dollar sign and nothing is resolved. To output a literal dollar sign, the string must therefore be single-quoted.
- Example behaviour: with `w = 'world'`, `'Hello $w'` yields the text `Hello $w`, while `"Hello $w"` yields `Hello world`.
- Scripts that were written when double-quoted strings were used to hold formulas with parameter access must be reviewed on import/migration, because those strings would now be interpolated; the importer should flag double-quoted strings containing `$` for review.
**Acceptance:** Run a script printing both quoted forms of a string with `$w`; the single-quoted form prints verbatim and the double-quoted form prints the variable value.

### ECS-002 Scripting-language version compatibility (final variables) `[later]`
**Shall:** Seized Schematic shall support the newer Groovy generation for scripts and shall document and tolerate the incompatibility of top-level `final` variables with older scripts.
**Details:**
- Under the current language generation, a `final` variable may not be declared at script top level (outside any method); doing so is invalid.
- A `final` variable is valid when declared inside a method body.
- Migration rule for old scripts: wrap the whole script body in a method (conventionally `main()`), declare the former top-level finals inside it, and call the method once from the script top. Reassigning inside the method after declaration follows normal language rules for the migrated example (the example increments a variable and prints it).
- A migration check should detect top-level `final` declarations in stored scripts and report them.
**Acceptance:** A script with a top-level `final def v = 5` is rejected/flagged; the same logic wrapped in `main()` and invoked runs and prints the incremented value.

### ECS-003 Script execution environment and implicit variables `[later]`
**Shall:** Seized Schematic shall give every script an execution environment with a defined set of implicit variables, argument passing and return handling.
**Details:**
- `self`: the calling object of the script, i.e. the action/selection-action object that invoked it. Printing it yields a bracketed name (in the reference it prints like `<<scriptName>>` for the action).
- `this`: the object the script is running on (the selected project component/object). Printing it yields an implementation-specific reference string.
- `obj`: the single selected or passed object (for selection actions the selected component; for root-type selection actions the mechatronic root or discipline root). `objects`: the list of all selected objects when several are selected; `objects.get(0)` is the first.
- Message scopes `PROJECT` and `LIBRARY` are predefined constants used when writing to the message collector; they select under which node (project or library) the message is filed.
- A script may declare helper methods, use `main(obj)` style entry methods, use `try/catch/finally`, and `return` a value (for example a list of created instances) to the caller. A bare `return;` ends the script early.
- Scripts can import supporting classes (collector, type lookup, name utility, copy/move helpers, instantiation, extension and utility APIs, comparator, literal-formula builder) by name; Seized Schematic shall expose equivalents under stable names (see following requirements).
- Selection-action attributes: a selection action may declare which kind of node it applies to (a normal component, mechatronic root, discipline root). Root-specific navigation methods are only valid for matching selection types.
**Acceptance:** Run a script on a component that prints `this`, `self`, and `obj`; each prints a non-empty, distinct reference.

### ECS-004 Engineering object interface and unit of work `[later]`
**Shall:** Seized Schematic shall provide an engineering-object interface common to all model objects and a unit-of-work interface as the data access layer for scripts.
**Details:**
- Engineering object methods available to scripts: `getUnitOfWork()` returns the unit of work in which this object is loaded; `isClassEO()` returns true if the object is a class; `isInstanceEO()` returns true if it is an instance.
- Unit of work: loads and manages objects for editing from the data store. Modifications made to engineering objects are visible to the application only after `saveChanges()`. Discarding the unit of work without saving drops all modifications (sandbox semantic).
- A script obtains its unit of work through `self.getUnitOfWork()` and passes it to helpers that need it (type lookup, absolute-name lookup, copy, move).
- Unit of work also offers `delete(eo)` and `saveChanges()` (see their own requirements).
**Acceptance:** Modify a parameter via a script without saving and verify the model is unchanged; repeat with `saveChanges()` and verify the change appears.

### ECS-005 Message collector and logger output from scripts `[later]`
**Shall:** Seized Schematic shall let scripts write info and error entries to the user message collector and to a named logger.
**Details:**
- Collector calls take five inputs in order: a scope (project or library), the source object (typically `self`; both the string `'self'` and the object are accepted), a placeholder for an optional related object (may be null), a category string (the examples use `Scripting`, `Script`, `Error`), and the message (string) or an exception object. Two operations: add info, add error. An error overload also accepts a message string plus the exception as separate trailing arguments.
- Error entries mark the run as having failed for the purposes of the abort-on-error command (see the abort requirement).
- Convention in examples: write a start banner and an end banner (script name between hash marks) around the work, and finally blocks to guarantee the end banner.
- A named logger can be obtained by name (example name "My logger") and used with an info method; its lines appear in the log suffixed by the logger name in angle brackets.
- Objects convert to text as `<<name>>`; lists convert to bracketed, comma-separated element texts.
**Acceptance:** A script writing one info and one error entry shows both in the message log with the given category; the run is flagged as failed.

### ECS-006 Scripting method catalogue `[later]`
**Shall:** Seized Schematic shall provide all scripting methods of the catalogue below with the stated receivers, parameters and return types.
**Details:**
The table lists name, parameters, return, area, and the registered script name used in selection actions.

| Method | Parameters | Returns | Area | Purpose |
|---|---|---|---|---|
| delete | eo | none | engineering object | Remove an object inside the unit of work. |
| evaluate | formula (string) | string-like result | engineering object | Evaluate a formula for a component. |
| perform | method name, arguments | any | engineering object | Call a script method of another engineering object. |
| getAllLibraryNames | none | list | project environment | Names of all imported libraries. |
| getAllMechatronicTopLevelComponents | libraryNames (list) | list | project environment | Top-level mechatronic components of the given libraries. |
| getAllProjectNames | none | list | project environment | Names of all existing projects. |
| getGlobalResourcePath | none | string | project environment | Path to the global resources. |
| getProperty | property (string) | string | project environment | Value of a runtime option from the initialization file. |
| getImportedLibraryNames | projectName | list | project environment | Libraries directly imported by a project. |
| getOutputDirectory (4 forms) | discipline object or project, optional create flag | string or folder object | project environment | Output/work directory. |
| getOutputDirectoryForProject, ...ForProjectName | project or name, createFolder flag | string | project environment | Session-specific output folder. |
| getPlaceholderNames (3 forms) | none / absolute type name / type | list | placeholder | Placeholder names (optionally type-filtered). |
| getPlaceholders (3 forms) | none / absolute type name / type | list | placeholder | Placeholder objects (optionally type-filtered). |
| getPlaceholderObjects (2 forms) | placeholder name / placeholder | list | placeholder | Instances on a placeholder. |
| instantiate (8 forms) | see instantiate requirement | component | placeholder | Create an instance. |
| isExtension | none | boolean | placeholder | Is this placeholder an extension point. |
| isExtensionPlaced | none | boolean | placeholder | Is this instance on an extension point. |
| isPlaceholderPlaced | none | boolean | placeholder | Is this instance on a placeholder or extension point. |
| removeExtensions | obj | none | placeholder | Delete instances on extension points. |
| updateExtensions (2 forms), updateExtensionsOneLevelOnly (2 forms) | obj, optional context | none | placeholder | Recompute extension points. |
| reorderPlaceholderObjects (2 forms) | placeholder or name, srcIndex, count, dstIndex | none | placeholder | Move a block of instances inside the slot. |
| sortPlaceholderObjects (2 forms) | placeholder or name, sortedBy formula | none | placeholder | Sort the instances of a slot by a formula. |
| saveChanges | none | none | unit of work | Persist the unit of work. |
| saveActiveEditor | none | none | editor | Persist pending edits of the active editor. |
| setValue | string | none | parameter | Store a literal string as parameter value. |
| setPrettyValue | formula | none | parameter | Store a formula as parameter value. |
| sort | list, comparator | list | general | Natural-number-aware sorting of strings. |
**Acceptance:** A conformance script calls each listed method once on a prepared model and none is reported as undefined.

### ECS-007 Calling scripts from scripts (perform) `[later]`
**Shall:** Seized Schematic shall let a script invoke a script method defined on another class by absolute name, with positional arguments or an argument array.
**Details:**
- Form: look up the class by absolute name through the type lookup (needs the unit of work, e.g. `TypeClass.findType(self.getUnitOfWork(), <absolute name>)`) and call `perform(<method name>, arg1, arg2, ...)`.
- Up to 10 positional arguments are supported. Beyond that, or optionally for fewer, pass one array of objects as the second argument (the reference shows arrays of 23 entries).
- Utility methods of the project environment (library/project names, output directories, ...) are reached this way on the built-in utility class.
- Exceptions thrown in a called script propagate to the calling script and may be caught there (see abort requirement).
**Acceptance:** Script A calls script B with 12 arguments through an array and receives B's return value.

### ECS-008 Reading parameters and calculated values `[later]`
**Shall:** Seized Schematic shall let scripts fetch a parameter object by name and read its calculated value.
**Details:**
- `getParameter(parameterName)`: receiver is a component; takes the parameter name string; returns the parameter object (value is obtained from it).
- `getCalculatedValue()`: on a parameter object; returns the current result of evaluating its formula; may raise an evaluation error if the formula fails.
- The calculated value can be any formula result type, including lists of objects (printed as bracketed lists of component names) and booleans.
- Typical flow: locate component by absolute name via the name utility with the unit of work; call `getParameter(name).getCalculatedValue()`.
**Acceptance:** On a component with a list parameter, the script returns the same list the formula engine displays.

### ECS-009 Evaluating a formula from a script `[later]`
**Shall:** Seized Schematic shall provide `evaluate(formula)` to compute an arbitrary formula string in the context of a mechatronic object.
**Details:**
- Input: a formula string (for example one that counts a list parameter and converts to text). Output: the formula result.
- Integer and floating results come back as boxed object types, not primitives; convert them to string explicitly when a string is needed.
- A failing formula (unknown member, wrong type) raises an evaluation exception which, if not caught, aborts the script.
- Typical use: evaluate, then store the result as a formula/pretty value into another parameter, then save the unit of work.
**Acceptance:** `evaluate` of a size-of-list formula returns the same count the parameter shows; a malformed formula raises the evaluation exception.

### ECS-010 Setting parameter values (setValue, setPrettyValue) `[later]`
**Shall:** Seized Schematic shall support writing a literal string value or a formula into a parameter from a script.
**Details:**
- `setValue(string)`: stores any string verbatim as the parameter value (example: set a boolean parameter to the text `true` or `false`; toggling by reading the current calculated value first).
- `setPrettyValue(formula)`: stores the argument as the parameter's formula. Absolute type names inside it are stored in a rename-safe form so that renaming a referenced class does not break the formula. Example value: the formula `=this.name`.
- May raise an evaluation error for invalid formula text.
- If the named parameter does not exist on the component, the pretty-value call in the reference example creates it (the component gains a parameter named as given).
- Neither call saves; follow with `saveChanges()`, after which the calculated value can be read to confirm.
**Acceptance:** After `setPrettyValue("=this.name")` and save, the calculated value equals the component name.

### ECS-011 Converting a calculated result into a literal formula `[later]`
**Shall:** Seized Schematic shall provide a literal-formula builder that turns a computed result into a formula which reproduces it, so a parameter result can be frozen.
**Details:**
- Supported value kinds: integer, double, boolean, string, pair, map, ordered map, bidirectional map, list, bag, set, and also mechatronic components and classes.
- Components and classes are written as guarded references of the shapes "if a reference to this absolute path exists then that reference else default" and "if a type with this absolute path exists then that type else default".
- Usage: take the calculated value of a parameter, build the literal formula from it, and set it with `setPrettyValue`.
**Acceptance:** Freezing a list-of-components parameter and then removing the source component yields the default branch instead of an error.

### ECS-012 Navigating the object model from scripts `[later]`
**Shall:** Seized Schematic shall expose the formula-language navigation members to scripts as getter methods, and provide specific navigation for roots.
**Details:**
- Naming rule: prefix `get` plus capitalised member name (for example `getMos()` for the directly subordinate components, `getRmos()` for all descendant components, `getMroot()`, `getDroot()`, `getMc()`, `getProject()`, `getPlaceholders()`).
- For mechatronic roots (not discipline roots) the members `mos`, `rmos`, `existsRelRef` are available in scripts; `relRef` is available on both mechatronic and discipline roots.
- `getMos()` on a component returns the list of child components; on the mechatronic root returns its top-level children; `getRmos()` returns all descendants depth-first.
- `existsRelRef('<relative path>')` returns true/false whether a discipline component exists below the root; `relRef('<relative path>')` returns it.
- Objects are looked up by absolute name through a name utility given the unit of work (`getObjectByAbsolutePath(name, uow)`), and library classes by `findType(uow, absoluteName)`.
- Selection actions that call root navigation must declare the matching selection type (mechatronic root or discipline root).
- Navigation can raise an evaluation exception.
**Acceptance:** Run `getMos()` and `getRmos()` on the same root: the second list contains the first and all deeper components.

### ECS-013 Querying placeholder content `[later]`
**Shall:** Seized Schematic shall return the instances placed on a placeholder of a component, by placeholder name or placeholder object.
**Details:**
- `getPlaceholderObjects(String placeholderName)` and `getPlaceholderObjects(Placeholder placeholder)`: receiver is the component owning the placeholder; return a list of the mechatronic objects installed on it, in placeholder order.
- Failure: if the placeholder does not exist on that component, a "placeholder does not exist" exception is raised.
- The placeholder object form is typically obtained from `getPlaceholders(type).get(0)`.
**Acceptance:** Query a placeholder holding two page instances and get both in order; a wrong name raises the not-existing exception.

### ECS-014 Deleting objects `[later]`
**Shall:** Seized Schematic shall let scripts delete an engineering object inside the unit of work.
**Details:**
- `delete(eo)` is called on the unit of work; deletion becomes permanent upon `saveChanges()`.
- Only components that are placeholder-placed (installed on a placeholder or extension point) may be deleted from the mechatronic structure; test `isPlaceholderPlaced()` first. Directly contained components cannot be removed this way.
- Possible failures: invalid formula (evaluation exception) and placeholder not existing.
- Argument is the project component installed on a placeholder or extension point.
**Acceptance:** Deleting a placeholder-placed Axis removes it after save; attempting on a direct child is refused.

### ECS-015 Removing extension-point content `[later]`
**Shall:** Seized Schematic shall provide `removeExtensions(obj)` to delete every instance sitting on extension points below a given object.
**Details:**
- `obj` may be a mechatronic component, the mechatronic root, or a placeholder.
- Provided by the extensions API; follow with `saveChanges()`.
- Instances on plain (manual) placeholders are not affected.
**Acceptance:** After running on a component whose extension points were filled, the component has no extension-placed instances left but keeps manually placed ones.

### ECS-016 Distinguishing placeholders from extension points `[later]`
**Shall:** Seized Schematic shall let scripts classify placeholder objects and the instances placed on them.
**Details:**
- `isExtension()` (on a placeholder object): true if it is an extension point, false if an ordinary placeholder.
- `isExtensionPlaced()` (on an instance): true if installed on an extension point, false if on an ordinary placeholder.
- `isPlaceholderPlaced()` (on an instance): true if installed on any placeholder or extension point; false if directly integrated. To tell extension from ordinary placeholders, combine with `isExtensionPlaced()`.
**Acceptance:** On a component with 3 extension-placed pages and 2 manually placed axes, isExtensionPlaced is true for 3 instances, isPlaceholderPlaced is true for 5, and 2 remain after excluding the extension-placed ones.

### ECS-017 Listing placeholders and placeholder names `[later]`
**Shall:** Seized Schematic shall list the placeholders (objects or names) of a component, optionally restricted to those that accept a given type.
**Details:**
- `getPlaceholders()`: all placeholders of the component as objects.
- `getPlaceholders(String absoluteTypeName)` and `getPlaceholders(TypeClass type)`: only placeholders on which instances of that type (or a class implementing the given interface) can be placed.
- `getPlaceholderNames()`, `getPlaceholderNames(String absoluteTypeName)`, `getPlaceholderNames(TypeClass type)`: the same filters returning names (strings).
- The type object comes from the type lookup with the unit of work and an absolute name.
- The direct list contains only placeholders of this component; order is definition order (the last one is reachable with `.last()`).
**Acceptance:** On a station with placeholders Schematic, SchematicPages, Mover, filtering by the schematic-page interface returns only SchematicPages.

### ECS-018 Updating extension points `[later]`
**Shall:** Seized Schematic shall provide full and single-level recomputation of extension points, each with an optional shared instantiation context.
**Details:**
- `updateExtensions(obj)` and `updateExtensions(obj, context)`: recompute all extension points under `obj` (component, mechatronic root or placeholder), including those inside existing and newly created children (recursive).
- `updateExtensionsOneLevelOnly(obj)` and `(obj, context)`: recompute only the extension points directly on `obj`; do not descend into existing or new children (the reference shows far fewer resulting components than the full update: 137 versus 361 on the tutorial project).
- Failure: placeholder not existing.
- The context form is intended for processing several objects in one script run: create one context for the first selected object, reuse it across the loop. Follow the documented pattern strictly and call `saveChanges()` afterwards.
- Provided by the extensions API.
**Acceptance:** On a project with nested extension points, the one-level update leaves strictly fewer components than the full update.

### ECS-019 Instantiating components: semantics `[later]`
**Shall:** Seized Schematic shall create new instances of library classes on placeholders or extension points through an instantiation API.
**Details:**
- Common inputs: instantiation target (a component or the mechatronic root under which the new object is placed); the class to instantiate (looked up by absolute name; or omitted when determined by the placeholder's required type); the instance name; a flag whether extension points inside the new instance are computed immediately.
- Name rules: a null instance name makes the system choose a unique name (the example creates `Move2` when `Move` exists, `Move3` next); the parameter docs also say a null name yields the class name. Explicit names are used as given unless the unique-name option applies (see overloads).
- Placement rule when no placeholder is given: the instance goes on the best fitting placeholder or extension point, searched from the last one backwards.
- With the extension flag true, internal extension points are calculated as part of creation; false skips this.
- Returns the created component. Changes are persisted on `saveChanges()`.
- The class passed must be an absolute name/type object; the target must own a matching placeholder.
**Acceptance:** Instantiating a class twice with null name yields two distinct, automatically numbered siblings.

### ECS-020 Instantiate overload family `[later]`
**Shall:** Seized Schematic shall provide the eight instantiate overloads below with the stated failures.
**Details:**
All overloads begin with the target, and return the new component.

| # | Further parameters | Placement | Failures |
|---|---|---|---|
| 1 | class, name, extensionsFlag | last-fitting placeholder/extension | no matching placeholder |
| 2 | class, name, extensionsFlag, placeholderName | named placeholder; with null name falls back to search | no matching placeholder (null name and no fit); placeholder not matching the class; placeholder not existing |
| 3 | class, name, extensionsFlag, placeholder (object) | the given placeholder object | no matching placeholder (null placeholder, no fit); placeholder not matching the class |
| 4 | class, name, extensionsFlag, context | search as in 1, with reusable context | no matching placeholder |
| 5 | class, name, extensionsFlag, placeholderName, context | as 2, with context | as 2 |
| 6 | class, name, extensionsFlag, placeholder, context | as 3, with context | as 3 |
| 7 | placeholderName, name, extensionsFlag (no class) | class derived from the placeholder's type; if the type is an interface with several implementations the call fails | placeholder not existing; no instantiable class; multiple classes possible |
| 8 | class, name, extensionsFlag, placeholder, makeNameUnique | placeholder given; if the explicit name is already used and the flag is true the name is made unique by appending a digit (name `Move2` becomes `Move22` on repeat); with the flag false an error is reported | placeholder not matching; no matching placeholder |

- When a placeholder is null and none can be derived, or an interface placeholder has several implementations, the no-matching-placeholder failure is raised.
- Overloads with a context follow the context rules of the next requirement.
**Acceptance:** Overload 8 with name `Move2` called twice produces `Move2` then `Move22`; with the flag false the second call fails.

### ECS-021 Instantiation context reuse `[later]`
**Shall:** Seized Schematic shall provide a reusable instantiation context object that accelerates multiple instantiations or extension updates for the same target in one script.
**Details:**
- Created through the instantiation API for one specific instantiation target: `createInstantiationContext(target)`. It caches the values and results of placement checks.
- Every instantiate and update-extensions variant accepts an optional context. Using it gives a speed advantage over repeated context-free calls.
- A context is bound to its target and must only be used for that target.
- Required pattern: create the context, perform all instantiations in a try block, save, and in a finally block call `context.deleteUnusedInstances()` to clean up speculative instances; deviating from this pattern may lead to changes not being stored.
- A script that creates multiple instances typically collects and returns them as a list.
**Acceptance:** Creating two instances with one context gives the same result as two context-free calls, and no leftover unused instances remain after cleanup.

### ECS-022 Copying objects `[later]`
**Shall:** Seized Schematic shall provide `CopyHelper.copy(uow, sourceName, targetName, newName)` to duplicate an instance under a given parent.
**Details:**
- `sourceName`: absolute name of the object to copy. `targetName`: absolute name of the parent that receives the copy: a project, a component or a placeholder. `newName`: name for the copy.
- If the name is taken at the target, a number is appended or the existing trailing number is incremented until a free name is found.
- Needs `saveChanges()` to persist.
**Acceptance:** Copying `...Feeder.Move` into `...Feeder` with new name `Move` produces `Move2`.

### ECS-023 Moving objects `[later]`
**Shall:** Seized Schematic shall provide `MoveHelper.move(uow, sourceAbsoluteName, targetPlaceholderAbsoluteName)` to relocate an instance from one placeholder to another.
**Details:**
- Source: absolute name of the instance. Target: absolute name of the placeholder that receives it (for example `...Move3.Axes`).
- The instance leaves its previous placeholder; name conflicts are resolved like in copy (suffix number).
- Persist with `saveChanges()`.
**Acceptance:** After moving `Move2.Axis2` to `Move3.Axes`, the first placeholder lacks it and the second contains it.

### ECS-024 Reordering instances in a placeholder `[later]`
**Shall:** Seized Schematic shall provide `reorderPlaceholderObjects` to move a block of instances within a placeholder.
**Details:**
- Forms: by placeholder object or by placeholder name; arguments srcIndex, count, dstIndex (zero-based).
- Effect: `count` consecutive instances starting at `srcIndex` are moved so that they start at `dstIndex`. Example: moving one instance from index 0 to 1 in `[Axis, Axis2, Axis3, Axis4]` gives `[Axis2, Axis, Axis3, Axis4]`.
- Valid range: srcIndex at least 0 and below the list size; dstIndex plus count below the list size (the reference states that bound as strict). Violations raise an index-out-of-bounds failure.
- Other failures: evaluation error; placeholder not existing.
**Acceptance:** The documented example reorders as shown; srcIndex equal to list size raises the bounds failure.

### ECS-025 Sorting instances in a placeholder `[later]`
**Shall:** Seized Schematic shall provide `sortPlaceholderObjects(placeholderOrName, sortedByFormula)` to sort placeholder instances by a formula.
**Details:**
- The formula has the same shape as the argument of the formula-language `List.sortedBy(...)`: a lambda-like expression such as `x | x.name`.
- Text keys are ordered with the configurator string comparator (embedded numbers compare numerically, see the sorting requirement). The reference run turns `[Axis, Axis3, Axis2, Axis4]` into `[Axis2, Axis, Axis3, Axis4]` with the name key; this illustrates a source inconsistency, so the implementation shall simply order by the key with the stated comparator.
- Failures: invalid formula (evaluation exception); placeholder not existing.
- Persist with `saveChanges()`.
**Acceptance:** Sorting four axes by name yields the order of the string comparator on their names.

### ECS-026 Project environment queries `[later]`
**Shall:** Seized Schematic shall let scripts query libraries and projects of the workspace.
**Details:**
- `getAllLibraryNames()`: names of all imported libraries.
- `getAllProjectNames()`: names of all existing projects (workspace-wide).
- `getImportedLibraryNames(projectName)`: only the libraries the given project imports directly.
- `getAllMechatronicTopLevelComponents(libraryNames)`: for the given list of libraries, the top-level mechatronic components (returned as absolute names, e.g. a station class).
- All are invoked through `perform` on the built-in utility class.
- A project name is obtained with `obj.getProject().name()`.
**Acceptance:** Using the imported-library list as input to the top-level-component query returns the station classes of those libraries only.

### ECS-027 Output directories `[later]`
**Shall:** Seized Schematic shall give scripts access to working/output directories of projects and disciplines, with optional creation.
**Details:**
- By discipline object: `getOutputDirectory(discObject)` returns a path string of the discipline's work directory; with `create` flag returns a folder object (creating on request).
- By project: `getOutputDirectory(project)` returns the project folder path as a string; with `create` returns a container object whose OS path is read from its location.
- `getOutputDirectoryForProject(project, createFolder)` and `getOutputDirectoryForProjectName(name, createFolder)`: absolute path string of the output folder for generated files; created if the flag is true and it is missing. In the job service and web deployments this folder is per session (the session id is part of the path).
- All variants can fail with a core exception carrying a status.
- Location differs between desktop and job-service installations.
- Discipline root is reached via `obj.getDroot().parent.getAbsoluteName()` then the name utility.
**Acceptance:** With create=true a missing project output folder is created and its path returned.

### ECS-028 Global resource path and runtime options `[later]`
**Shall:** Seized Schematic shall let scripts read the global resource path and runtime options from the configuration file.
**Details:**
- `getGlobalResourcePath()` (utility API) returns the global-resources folder path configured in the initialization file; in a local desktop run it can also be read as a system property named after that option; if unset the property read yields null.
- `getProperty(name)` returns the value of a named runtime option from the initialization file.
- The job-service environment must use the utility API variant.
**Acceptance:** With the option set to a relative path, both reading methods return it; when unset the null case is handled.

### ECS-029 Saving: unit of work and active editor `[later]`
**Shall:** Seized Schematic shall persist script changes with `saveChanges()` and editor edits with `saveActiveEditor()`.
**Details:**
- `saveChanges()` on a unit of work: stores all changes to the contained engineering objects; no return value.
- `saveActiveEditor()` (utility API): stores unsaved edits of the currently active editor; usable from a button defined in a form UI, bound by an action element with the script name, an argument that passes the current object, button type and label text.
**Acceptance:** A button on the form UI saves the editor and the message log prints "Editor saved".

### ECS-030 Handling formula errors in scripts `[later]`
**Shall:** Seized Schematic shall abort a script on an unhandled formula error and let scripts catch the evaluation exception.
**Details:**
- Unhandled formula error: whole script is cancelled.
- Catch the evaluation exception around `evaluate()` and similar; log an error to the collector; set defaults; optionally return early or a value.
- The message of such an exception names the failing member and the object (e.g. invoking a missing parameter accessor on a component).
**Acceptance:** Evaluating a formula that references a missing parameter inside a try block logs an error and execution continues to the cleanup code.

### ECS-031 Aborting a run on script errors `[later]`
**Shall:** Seized Schematic shall let scripts stop complex processing and have the surrounding action discard model changes when an error was logged.
**Details:**
- An action may include an abort-if-error command; when any error entry was added to the collector, the action ends and its model changes are not stored.
- Three ways for a script to terminate nested/recursive work: (1) log the error and set a global abort flag that loops and recursions check after each step; (2) throw a user script exception carrying an id and an optional text, caught in the main script, which handles only the ids it expects and rethrows others; (3) combine with ordinary return.
- The mechanism also works across script-in-script calls: an exception thrown in the called script can be handled in the caller.
- The traversal example iterates components via a "mechatronic components" getter, recursing for children, aborting on a child named "unknown".
**Acceptance:** A recursive traversal hitting the sentinel logs one error, stops all further processing and the action reports failure.

### ECS-032 Natural-order string sorting `[later]`
**Shall:** Seized Schematic shall provide a string comparator that sorts embedded numbers numerically, for scripts and for the formula language.
**Details:**
- Sorting strings like Text1, Text2, ..., Text10, Text11 yields numeric order (Text10 after Text2) rather than character order. Example: `[text5, text30, text10, text1, text2]` becomes `[text1, text2, text5, text10, text30]`.
- Usable with array sorting and list sorting helpers; the same comparator sorts string lists in the formula language.
**Acceptance:** The example list sorts into the stated order for both array and list.

### ECS-033 Job definition files: purpose, format, structure `[later]`
**Shall:** Seized Schematic shall read job definitions as XML files that describe the unattended creation of a project and its outputs.
**Details:**
- A job definition lists the commands/actions a worker must perform to create a new project or produce target data. File extension in the reference is `.jmx`.
- Must begin with an XML declaration naming XML version and character set (UTF-8 in the examples; version 1.0 or 1.1 appear); a missing header makes the file invalid.
- Structure: elements with attributes; every element has opening and closing tags unless it has no content, where a self-closing tag is used. Nesting and allowed children are fixed by a schema file; a schema location can be referenced from the root.
- Comments start with `<!--` and end with `-->` and may span several lines; commented-out blocks (for instance a disabled action) are ignored.
- A definition need not be a single file: see fragments.
- Attribute values that start with `=` are evaluated as formulas (see the jobdefinition requirement).
**Acceptance:** A file with header, comment-disabled action and three active actions runs only the three actions; removing the header is rejected.

### ECS-034 Fragments and file inclusion `[later]`
**Shall:** Seized Schematic shall support splitting a job definition into fragments merged with an XML-include element.
**Details:**
- Element include with attribute `href` (required) and namespace declaration for XInclude (`xmlns:xi`), required unless already declared on the root.
- `href` may be a relative URI (relative to the including job definition file's location, may use sub-folders or parent folders) or an absolute `file:///` URI (three slashes).
- The included file must be well-formed XML. Examples of fragments contain a nested actions block; the include may appear inside actions, anywhere any number of times.
- The include element has no children.
- Nesting an actions block inside actions is allowed.
**Acceptance:** A main definition including a fragment of three update-extension actions executes them in place, in order.

### ECS-035 jobdefinition root element and attributes `[later]`
**Shall:** Seized Schematic shall treat `jobdefinition` as the mandatory root with the attributes below.
**Details:**

| Attribute | Use | Values / default | Meaning |
|---|---|---|---|
| name | required | text or formula starting with `=` | Job name. May combine static text with `trigger.fileName` or `trigger.currentJobId`; may contain conditionals. |
| model | required | path to the base model file | Path of the base model (UNC allowed). Relative paths are resolved against the repository folder if one is configured; if none, against the job definition file's location. May be a formula: `=trigger.filePath` (the model arrives through the file trigger; a matching filter must be set) or `=trigger.params.<name>` (the model path is a parameter of the web call). |
| priority | optional | low / high / highest priority job; default none | Considered when starting jobs; shown in the worker UI. |
| successMailRecipients | optional | comma-separated e-mail addresses | Notified on success. |
| failedMailRecipients | optional | comma-separated e-mail addresses | Notified on failure. |
| workerMutex | optional | name | Exclusion per worker. |
| globalMutex | optional | name | Exclusion across all workers. |
| xmlns:xi | required unless on include | XInclude namespace | Enables inclusion. |
| continueOnError | appears in the examples (true/false); not in the attribute table | boolean | Evidently controls whether the run continues after a failing action; the implementation shall support it and document the assumption. |

- Allowed children (at most one of each): file trigger, web service trigger, actions, custom.
- Examples of dynamic naming: a conditional formula that builds a name like Conveyor_Belt_..., Conveyor_Roller_..., Conveyor_Chain_... from which web parameters are non-empty (using `size > 0` tests with an empty/null/error fallback).
**Acceptance:** A job definition whose model attribute is `=trigger.filePath` takes the model file from the incoming folder.

### ECS-036 Job identity and naming `[later]`
**Shall:** Seized Schematic shall give every job a unique name and a unique id.
**Details:**
- Job name (reported as the trigger's job-name property) = value of the `name` attribute + underscore + timestamp in the pattern year-2-digit, month, day, underscore, hour, minute, underscore, seconds plus milliseconds (`yyMMdd_HHmm_ssSSS`), in the service's local time. This makes every job name unique.
- The job list shows jobs (and the per-job result folders containing results, the definition used and the message log) under these names.
- A job id (UUID) is also assigned and is available as the current job id.
- Name evaluation may use regular expressions through the formula language.
**Acceptance:** Two jobs from the same definition started a second apart get different names.

### ECS-037 Preventing parallel execution (mutexes) and priorities `[later]`
**Shall:** Seized Schematic shall allow definitions to serialise conflicting jobs with a per-worker and a global mutex.
**Details:**
- When the number of parallel jobs setting exceeds 1, jobs may run concurrently; mutexes exclude specific combinations.
- `workerMutex`: jobs whose definitions carry the same name never run in parallel on one worker (for a resource a worker owns exclusively, such as the electrical CAD adapter); they run sequentially. Jobs without a mutex or with another mutex name stay parallel.
- `globalMutex`: same name means no parallel run across all workers (for shared resources such as database writes).
- Priority: low, high, highest; unspecified means normal. Highest or high priority jobs are taken from the queue earlier.
**Acceptance:** Two jobs with workerMutex "ecad" on a 2-slot worker run one after the other; a third job without a mutex runs concurrently.

### ECS-038 Notification e-mails `[later]`
**Shall:** Seized Schematic shall send job-end e-mails to the addresses in the definition when enabled in settings.
**Details:**
- Recipient lists are comma-separated in `successMailRecipients` and `failedMailRecipients`.
- Sending only happens if the "send mails on success" / "send mails on failure" settings are enabled and valid SMTP server details are configured.
- A model-side command can send a mail at the end of the run (referencing output folder, failed folder and job name).
**Acceptance:** With failure mails enabled and an SMTP server configured, a failing job mails all listed recipients.

### ECS-039 Trigger properties available to job definitions `[later]`
**Shall:** Seized Schematic shall expose trigger properties to formulas and action arguments with the `trigger.` prefix.
**Details:**
Each property exists in a plain form and a getter form (`trigger.getX`).

| Property | Valid for | Value |
|---|---|---|
| currentJobId | file trigger | Unique job id (UUID). |
| fileName | file trigger | File name of the trigger file without extension. |
| fullFileName | file trigger | File name with extension. |
| fileExtension | file trigger | Extension only. |
| filePath | file trigger | Absolute path of the file that started the job. |
| params | web service trigger | Request parameters; access a single key as `trigger.params.<key>` or `trigger.params.value('key')`; the whole map can be passed as an argument. |
| json | web service trigger | The transferred JSON structure (default key `json`, renamed by the alias element). |
| additionalResultsDir | both | Folder for extra result data (for example exported project exchange files). |
| outputFolder | both | Output (success) folder path. |
| failedFolder | both | Failure folder path. |
| jobName | both | Unique job name (definition name + timestamp). |

- The doc table lists current job id under actions only; the implementation shall make it available in both trigger kinds.
**Acceptance:** An action argument `List{trigger.additionalResultsDir + 'proj.px', true}` resolves to the results folder path plus the file name.

### ECS-040 File trigger, incoming folder, filter `[later]`
**Shall:** Seized Schematic shall start jobs when a file matching a filter appears in a watched incoming folder.
**Details:**
- File trigger element has no attributes; children: incoming folder (exactly 1), output folder (0..1), failed folder (0..1), filter (exactly 1).
- Incoming folder (`value`, required): folder (UNC permitted) where input files are placed; relative paths resolve against the repository folder when configured, otherwise absolute paths are required.
- Filter (`value`, required): wildcard patterns, several separated by a vertical bar, e.g. `*.xlsx|*.xls`; example defaults listed: xls, xlsx, imx.
- Files that are locked by another process (for example an office document still open) are skipped until they are free; hidden files are ignored.
- If the model attribute is `=trigger.filePath`, the incoming file is itself the model (filter must match the model file type).
**Acceptance:** Copy a matching file into the incoming folder: a job starts; a hidden file or a locked file does not start one until unlocked.

### ECS-041 Output and failure folders `[later]`
**Shall:** Seized Schematic shall store job results in an output folder on success and in a failure folder on error, both optional.
**Details:**
- Output folder (`value`, required when the element is used): receives the job definition and generated data on success. Optional; without it nothing is stored on success. It is required for registering download files.
- Failed folder: receives the job definition and data created so far on error. Optional; without it nothing is stored on error.
- Relative paths resolve against the repository folder; UNC allowed.
- For the web trigger: failed folder keeps source files and the log; if it is omitted, result data go to the output folder even on failure; if both are omitted no logs or results are stored (useful when many jobs deliver results through the result-command with the job status).
**Acceptance:** A failing job without failed folder but with output folder leaves its data in the output folder.

### ECS-042 Web service trigger element `[later]`
**Shall:** Seized Schematic shall support web-service-triggered jobs configured with the elements below.
**Details:**
- Trigger element has no attributes. Children: JSON alias (1; `value` = key name of the JSON node holding custom data, default key `json`), output folder (1), failed folder (1), plus a listening port element (`value` 1-65535, required) that sets the port the service listens on.
- The incoming POST body may have a `params` object (string key/values) and a node (default `json` or the alias) with free-form JSON. That JSON can be written into a map-type parameter by a dedicated command; the parameter name is configured in model variables of the command and the parameter must exist on the component.
- Example flow: import a project exchange file given by param, write JSON to parameter, export the model as file, mark it for download.
- Supported operations through this trigger: submit job, submit and put first in queue, query status, callback, download.
**Acceptance:** A POST with a custom alias key results in the JSON being available under that alias to the action.

### ECS-043 Starting jobs by URL or HTML form `[later]`
**Shall:** Seized Schematic shall accept job requests via URL query strings and HTML form posts.
**Details:**
- URL syntax: `http://<host:port>/jobs/request/<definitionName>?k1=v1&k2=v2...`; the keys become `trigger.params`. A GET returns the job progress page.
- HTML form: a page with a form whose action is that URL and method post; inputs become params (name to value). Multiple inputs with the same name merge into one value separated by tab characters. A submit input creates the job. A parameter named like a queued-job-name option may be passed to label the queued job.
- Progress can be checked with the standard means (the sample status page template).
**Acceptance:** Submitting the sample form with 5 inputs yields params with the 5 keys.

### ECS-044 REST API for jobs `[later]`
**Shall:** Seized Schematic shall expose a REST API (JSON) for submitting, prioritising, inspecting and removing jobs.
**Details:**
- Submit: POST `/api/jobs/request/<definition>` with JSON `{ "params": {...}, "json": {...}, "callback": {"href": url} }`. The catalog-portal style callback key may also be supplied. URL query parameters are ignored on POST. Response: job object with id and status at creation.
- Put to head of queue: POST `/api/jobs/<job-id>?to=highestPriority` (body as for submit).
- Status: GET `/api/jobs/<job-id>`.
- Remove from queue: DELETE `/api/jobs/<job-id>`; errors come back as a JSON message.
- Downloads: GET `/api/jobs/<id>/downloads` and the file link.
- Content negotiation: JSON in, JSON out.
- Client pattern: submit, remember id, poll status until finished-successfully or finished-in-error (compare case-insensitively), optionally move to head, optionally delete.
**Acceptance:** Submit then poll until completion; delete of a queued job removes it.

### ECS-045 Job status query `[later]`
**Shall:** Seized Schematic shall report job state and details via status requests.
**Details:**
- States: queued (waiting for a worker), running, finished successfully, finished in error.
- Response fields: id, status, last message text, input data (params and callback), job definition (name, worker data of type jmx with name, continue-on-error, base model file, mail recipients, action list with name and args), service data, job name, executing worker URL, duration in milliseconds (completed jobs), result data, self link, and links to logs, repository and (completed) downloads.
**Acceptance:** A running job returns state running and its current message; a completed one adds duration.

### ECS-046 Completion callback `[later]`
**Shall:** Seized Schematic shall call back a URL given at submission when the job completes.
**Details:**
- The service POSTs the job object (same shape as the status response, including downloads link) to the callback href; the answer is ignored.
- A catalog-portal callback variant (a different input key naming the portal URL) is also supported with the same body.
**Acceptance:** A local listener receives one POST after completion.

### ECS-047 Marking and downloading result files `[later]`
**Shall:** Seized Schematic shall let jobs publish generated files for download.
**Details:**
- Files must be announced during the run through a mark-for-download command (one call per file), taking the file path inside the output folder. An output folder must exist.
- GET on the job's downloads link returns a list of entries with title and a file link; the file link downloads the file.
- The command is implemented in the model by a script calling the job API `markFileForDownload(path)`.
- Browsers must allow pop-ups for the application to download targets.
**Acceptance:** After marking two files the downloads list contains both with working links.

### ECS-048 Actions block and action elements `[later]`
**Shall:** Seized Schematic shall run the actions listed in a job definition strictly in document order.
**Details:**
- `actions`: exactly one under the root; may contain any number of actions, nested actions blocks and includes; no attributes.
- `action`: attributes `name` (required; absolute name of the action or command, e.g. an extension-update action) and `arguments` (required; formula-language list expression such as `List{a, b}`, can include `trigger.*` and model lookups like `absRef('Project.Mechatronic.Feeder')`). No children.
- Static method call: name is `<class absolute name>:<method>`; the method must be defined on a component as a class-level method with arguments; the language of its code is selectable (e.g. Java).
- Arguments may be prefixed by `=` or not; both appear.
- Typical sequence: import project file, update extensions, set result data, export, save object, export model, mark for download.
**Acceptance:** Actions run in order, a static method receives the list items as its arguments.

### ECS-049 Custom block and job status page `[later]`
**Shall:** Seized Schematic shall allow a job definition to name a custom HTML page that renders the job status.
**Details:**
- `custom` block (children: one status-page element); must appear before the actions block.
- Status page element `value`: HTML file name; path is relative to the repository folder; absolute paths are invalid; if the file has the standard name for status pages the relative path alone is enough.
- The page is shown in the job monitor while the job is generated, for both trigger kinds. A sample catalog-portal style page template ships with the product.
**Acceptance:** A job with a custom page shows that page in the monitor; an absolute path is rejected.
