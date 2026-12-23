# ADR-0181: Configurator scripting

**Status:** accepted (2026-12-01) · **Spec:** ECS-001 to ECS-005, ECS-029, ECT-001, ECT-002, ECT-007 (T11.50); the
API surface grows in T11.51 to T11.53 · **Builds on:** ADR-0093 (scripting), ADR-0096 (plugins), ADR-0172 (the
model store and its unit of work), ADR-0176 (configurator commands and actions)

## Context

The configurator lets model authors add their own methods. A method lives on a library component or on a command.
A command runs on demand, usually from a context-menu sequence action. A component's method runs after the
component is instantiated, or when a form or a formula calls it by name.

Methods come in two tiers (ECT-001):

* scripts, embedded in the model and run by the application;
* native methods, built outside and loaded as plug-ins.

The reference's scripts are Groovy. Seized Schematic already has a sandboxed script language: Rhai (ADR-0093),
run on a worker thread that asks the main thread for everything it needs. A script method needs more than a
loaded script does:

* the component it runs on (`this`);
* its caller (`self`);
* the selection (`obj`, `objects`);
* arguments and a return value;
* engineering objects to read and write, inside a unit of work it saves or drops (ECS-004);
* a message collector whose errors fail the run (ECS-005);
* saving the active editor (ECS-029).

The probe behind this ADR (rhai 1.27) established three facts:

* `"…"` strings are literal and backtick strings interpolate `${…}`;
* strict variables mode rejects a function that reads a top-level variable;
* `this` can be bound only when the host calls a function, not at a script's top level.

## Decision

* **Methods are model objects.**
  * A `config_method` sits under a class or under a `config_command`. A command lives in a unit and is named
    absolutely like a class (`L.Tools.IncrementValue`).
  * A method holds its name, its language (`script` or `native`), a static flag, its arguments (one `name: Type`
    per line), and either a Rhai body (script) or the id of a plug-in action (native).
  * Running a command runs its method named `execute`, or its only method.
  * A class's method named `afterInstantiation` runs after an instance of the class is created: by a drop, by the
    create-instance command or by a form's instantiation. The class's other methods run when called by name:
    a form's `:Name` action, or a command whose name is the method's.
* **A command id that is no registered action names a model command.** `run_config_command` resolves it by
  absolute name. So sequence actions, forms, formulas (`type('…').execute(…)`) and jobs call user commands
  exactly as they call built-in ones.
* **A script body runs as a function.**
  * The application splits the body at its top-level `fn` definitions. They stay top-level functions; the rest
    becomes the body of a generated function, called with `this` bound to the component it runs on. Its
    parameters are, in order: `self`, `obj`, `objects`, `PROJECT`, `LIBRARY`, `collector`, then the method's declared
    arguments.
  * Line numbers in errors are mapped back to the body.
  * A `return` ends the method and gives its value to the caller, who receives it as formula data.
* **ECS-001 maps onto Rhai's two string forms.** `"Hello $w"` stays verbatim, the reference's single-quoted
  form; `` `Hello ${w}` `` interpolates, its double-quoted form. The method editor's help says so.
* **ECS-002 is Rhai's strict variables mode.** A function reading a top-level variable is a compile error. The
  editor reports it when the method is checked or saved, and a run refuses it. The same logic in a `main()` that
  the body calls runs.
* **Engineering objects** are a script type `Eo` (an object id).
  * Printed, it is `<<name>>`; a list of them prints `[<<a>>, <<b>>]`.
  * Reading: `name`, `get(parameter)`, `isClassEO()`, `isInstanceEO()`, `getUnitOfWork()`.
  * Writing: `set(parameter, value)`, on the unit of work.
* **Each run has its own unit of work** (ECS-004), held by the main thread.
  * It is a working copy of the model; reads see the run's own writes.
  * `saveChanges()` commits what the run changed, as one undo step labelled with the method, and clears the
    changes. `delete(eo)` removes an instance.
  * Whatever is unsaved when the run ends is dropped.
* **The message collector** (ECS-005):
  * `collector.addInfo(scope, source, related, category, message)` and `addError(…)` write the configurator's
    message log under the running action, the category in brackets.
  * `addError` also has the six-input overload with a separate exception text.
  * An error entry fails the run: the caller gets an error, so a sequence's abort-on-error stops after it, and
    the unsaved unit of work is dropped.
  * `getLogger(name).info(text)` writes `text <name>`, and `print` writes an info line.
* **`saveActiveEditor()`** saves the active configurator editor: the class editor that has the focus, else the
  model. A form button runs it through an action naming a command whose script calls it.
* **Native methods are plug-in actions.**
  * A native method names an action id, typically one a plug-in registers (ADR-0096).
  * It runs with `This` (the component's absolute name) and `Param1…ParamN` (its arguments) in the calling
    context.
  * Scripts and native methods sit side by side on one command or class.
* **The method editor** is a page of the class editor and of the command editor. It holds the method list (add,
  remove, name, language, static, arguments) and a code editor with:
  * line numbers and Rhai highlighting;
  * search and replace;
  * Tab and Shift+Tab indenting or outdenting the selected lines;
  * its own undo and redo history, covering those changes as well as typing.

## Alternatives considered

* **Groovy through a JVM.** That would bring a second runtime, a second sandbox and a dependency the
  application has avoided. Rhai already runs the program's scripts.
* **Scope variables instead of function parameters.** Rhai has no variable named `this`, and a top-level script
  cannot have it bound.
* **Editing the model directly from scripts.** It is simpler, but loses ECS-004's sandbox: a failing script
  would leave half its changes.
* **Running every class method after instantiation.** That would make every helper an automatic hook, so the
  named hook was chosen.

## Consequences

* `seized-core::config_method` holds the model side, including the split of a body at its functions; the
  application holds the engine, the requests and the editor.
* T11.51 to T11.53 add API functions (navigation, instantiation, copy, move, sort, extensions) to the same
  module and request set.
* Scripts written for the reference need translating: the strings, `def`, `final` and Java imports. T11.53's
  migration check reports the constructs it can detect.

## Amendment (T11.51): reading the model

* **Parameters**: `getParameter(name)` gives a parameter object; `getCalculatedValue()` evaluates it as the
  formula engine does (on the run's unit of work); `setValue(text)` stores a literal of its type (or a formula
  when the text starts with `=`); `setPrettyValue(formula)` stores a formula (`=` added when missing). Neither
  saves.
* **`evaluate(formula)`** runs a formula on the component; a failure is a script error whose text starts with
  `EvaluationException:`, so `try … catch` handles it and an unhandled one ends the run.
* **`perform(name, …)`** runs a class's script method on an object (its class's for a component) with up to ten
  positional arguments, or one array of them. The called method runs with a unit of work of its own, read from the
  model as saved: the caller saves first when the callee must see its changes.
* **Navigation**: `getMos`, `getRmos`, `getMroot`, `getDroot`, `getMc`, `getProject`, `getParent`, `existsRelRef`
  and `relRef` evaluate the formula members of those names; `name` is a property and a method.
* **Placeholders**: `getPlaceholders([type])` (objects), `getPlaceholderNames([type])`,
  `getPlaceholderObjects(name or placeholder)` (in order; a missing placeholder is a "does not exist" error),
  `isExtension()`, `isPlaceholderPlaced()`, `isExtensionPlaced()`, `removeExtensions(obj)`,
  `updateExtensions(obj[, context])` and `updateExtensionsOneLevelOnly(obj[, context])` on the unit of work.
* **Literal formulas** (`literalFormula(value)`): the formula reproducing a value; a component becomes
  `if existsRef('P.A') then ref('P.A') else null endif` and a class the same with the new formula function
  `existsType`, so a frozen value falls back to null once its source is removed.
* **The environment** is global functions rather than a utility class reached through `perform`:
  `getAllLibraryNames()`, `getAllProjectNames()`, `getImportedLibraryNames(project)`,
  `getAllMechatronicTopLevelComponents(libraries)`, `getGlobalResourcePath()` (the setting
  `user.configurator.global_resource_path`, null when empty), `getProperty(setting)` and the output folders
  (`<model folder>/output/<project>`, created on request), `getObjectByAbsolutePath(name, uow)` and
  `findType(uow, name)`. `sort(list)` sorts in natural order.
* **Aborting** uses Rhai's `throw` and `try … catch`: a thrown value ends nested functions up to the nearest catch,
  and an error logged to the collector fails the run (T11.50).

## Amendment (T11.52): changing the model

* **One core module, `seized-core::config_placement`,** holds every structural change a script makes: deleting,
  instantiating, copying, moving, reordering and sorting. Each returns changes for the run's unit of work, so
  nothing is stored before `saveChanges()`. Failures carry a kind; their text starts with the exception name a
  script tests for (`NoMatchingPlaceholderException`, `PlaceholderNotMatchingException`,
  `PlaceholderNotExistingException`, `NoInstantiableClassException`, `MultipleClassesPossibleException`,
  `NameNotUniqueException`, `NotPlaceholderPlacedException`, `IndexOutOfBoundsException`, `EvaluationException`).
* **Deleting** (`uow.delete(eo)`) takes only components placed on a placeholder or extension point.
* **Instantiation** (ECS-019, ECS-020): `instantiate(target, …)` with the eight overloads. The target is a project,
  its mechatronic root (the component goes directly onto it, by the level rules) or a component (onto a
  placeholder). The class is an absolute name or a type object from `findType`. Without a placeholder the last
  fitting one with room is taken, searching backwards in definition order. A null name gives the class's simple
  name, numbered from 2 when taken (`Move`, `Move2`); overload 8's unique flag appends the same way (`Move2`,
  `Move22`). Overload 7 takes the placeholder's type when it is instantiable, else its only instantiable class.
  Overloads 1 and 7 have the same shape; a text without a dot is a placeholder name.
* **Contexts** (ECS-021): `createInstantiationContext(target)` gives a handle bound to the target; using it for
  another object is an error. Placement checks run on scratch copies (ADR-0189), so there are no speculative
  instances and `deleteUnusedInstances()` does nothing. No cache is kept: none was measured to be needed.
* **Copy and move** (ECS-022, ECS-023) are the namespaces `CopyHelper::copy(uow, source, target, name)` and
  `MoveHelper::move(uow, source, placeholder)`, by absolute names; a placeholder is named after its component
  (`P.Feeder.Move3.Axes`). A taken name has its trailing number incremented (`Move` → `Move2`, `Axis2` → `Axis3`).
  A copy into a component keeps the source's placeholder when that fits, else searches as instantiation does.
* **Placeholder order** (ECS-024, ECS-025) is stored: `config_instance.position` on the components of a
  placeholder, written by reordering, sorting and moving; components without one follow in creation order, so new
  ones go last. `cc::held` is the one reader of a placeholder's content. Reordering needs the block inside the list
  at both ends (`src + count <= size`, `dst + count <= size`). Sorting evaluates the key block through the formula
  language's `collect` and orders texts with the natural comparator (ECS-032), numbers by value.
* **Placeholders are listed in definition order** (`cc::placeholders`): the farthest superclass's first, an override
  keeping the place of what it overrides. ECS-017's `.last()` and the backwards search depend on it; `first()` and
  `last()` are defined on arrays.

## Amendment (T11.53): native methods in plug-ins

* **A plug-in registers native methods in its manifest** (ECT-005): `methods` entries name the class or command
  (`type`, absolute), the method, its argument types in order, the static flag, and the plug-in action that runs it.
  The model stays the source of the signature: `config_method::check_registration` compares a registration with
  the model's method (native, same argument types, same static flag) and names the difference.
* **Checked at load and at model open.** Loading a plug-in whose registration does not match the open model is
  refused. Without a model there is nothing to check; opening one checks every loaded plug-in, reports a mismatch
  in the message log, and running that method fails with it. Checking again at run time keeps a model edited after
  load from running a mismatched method.
* **Running.** A native method a plug-in registers runs that action with `This` and `Param1…ParamN` (T11.50); one
  that no plug-in registers runs the action its native field names, so a built-in action still serves as a native
  method.
* **The SDK** (`plugins/sdk`, `seized-plugin-sdk`) holds the ABI of ADR-0096 behind a `Plugin` trait and an
  `export!` macro. Built for the host instead of WebAssembly, its requests go to a test harness that records and
  answers them, so a plug-in's code runs under `cargo test` and a native debugger (ECT-008): the program's
  WebAssembly interpreter cannot be stepped into, and an attachable debug channel into it would be a second
  runtime to maintain for the same purpose.
* **The drop-in folder** (`<configuration folder>/dropins`) loads every plug-in in it at every start (ECT-006),
  after the listed ones and without being listed. The configuration folder rather than the installation's, because
  the installation is read-only (T11.61).
* **The conformance checklist** (`seized-schematic-cli plugin check`, ECT-004) reads the module without running
  it, then instantiates it for the manifest: file name, imports (only the host's two; a WASI import is the
  reference's non-empty execution environment), required exports and signatures, API version, manifest, and for a
  method plug-in no UI contributions.

## Amendment (T14.27): the names of the methods stay

**Spec:** ECS-006, ECT-009, ECT-038.

* The scripting methods keep the names of the specification's catalogue (`getPlaceholders`, `setPrettyValue`,
  `updateExtensionsOneLevelOnly`, …). People move methods from existing models, and the conformance test calls each
  name and form of the catalogue. A second set of names would only give every method two spellings.
* `literalFormula` gives a formula that reads back for every value, texts and numbers inside lists and maps included.
