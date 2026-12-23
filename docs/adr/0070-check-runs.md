# ADR-0070: The check-run engine

**Status:** accepted (2026-11-13) · **Spec:** RPT-001…005, PRJ-013, PRJ-036 · **Builds on:** ADR-0001 (the generic
object store), ADR-0003 (sessions)

## Context

Project checks report inconsistencies as *messages*:
* a six-digit number, whose first three digits name the message class;
* a category (error, warning, note);
* the object, page and position it concerns.

Each message is produced by a check that a *check scheme* switches on or off and categorizes. The scheme says per
message which type of check runs it (no, offline, online/offline, prevent errors, module-specific). Schemes are
project data that travel with the project and are exchanged as files. Results are stored, at most 10,000 of them,
and summarized per class with date, version and duration (PRJ-036).

Later tasks add many checks (T5.30…T5.32), online checks and "prevent errors" (T5.32), the message management
dialog (T5.30) and checks of part master data in the parts database (T5.32). The engine has to take all of these
without changing shape.

## Decision

* **A rule is a value implementing `check::Rule`:**
  * its message number;
  * its English text with `{1}`, `{2}` argument slots;
  * its help text;
  * its default category;
  * the types of check it allows;
  * `check(&CheckContext) -> Vec<Finding>`, run over the pages and objects in scope.

  The built-in rules form one registry (`check::rules()`); new checks are new rules. The message classes are the
  spec's list, numbered 001…028 in its order.
* **Messages are stored objects** of class `check_message` under the project root. Each holds:
  * the number, category and type of check that produced it;
  * the object and page it concerns, with its device tag and position at the time;
  * the arguments and the completed flag;
  * the generator.

  The text is not stored: it is the rule's text rendered in the dialog language when shown (RPT-001), with the
  stored arguments.
* **A check scheme is a scheme set** (`check.schemes`) of the project, like the other project schemes. Each scheme
  maps a message number to its category and type of check (and trade filter, T5.30); a message it does not name
  takes its rule's defaults. Schemes are exported, imported and synchronized like every scheme set (PRJ-013), and
  "Default" ships with every rule offline.
* **An offline run** (RPT-005):
  * removes the previous messages;
  * runs every rule the scheme sets to offline or online/offline over the scope (the project, structure nodes or
    pages);
  * stores the first findings up to the project's message limit (RPT-003);
  * records per class a `check_status` object with date, program version, scheme, counts by category and duration
    (PRJ-036).

  All of this is one undoable step returning changes, like every other edit.
* **Online checks and "prevent errors"** (T5.32) hook into the session's rules (ADR-0064's `Rules` hook): the
  scheme's online rules run on the touched objects after each edit, and a "prevent errors" finding refuses the edit.
  This ADR fixes only that rules are scope-driven, so the same rule runs offline over a scope and online over the
  objects an edit touched.

* **Modules compute, rules report** (T5.30). A module that finds inconsistencies returns `check::Issue`s: the
  object concerned, the number of the message that reports it, and the message's arguments. A generic rule per
  message number turns them into findings. The number, text, help and category stay in `check.rs`, where the
  scheme lists them, and the condition stays with the module that owns the data.
  * Terminals, distributed terminals, cables, the PLC model, PLC address ranges and potential definitions report
    this way.
  * Rules that need the project's settings (connection update options, address schemes, automatic function
    texts) read them from `CheckContext::settings`.

* **Online checks are the session's rules** (T5.32). `check::OnlineChecks` implements `command::Rules`, the hook
  every edit already passes through.
  * After an edit, its `derive` stores the findings of the scheme's online/offline messages that are not stored
    yet. They join the edit's own undoable step, so undoing the edit takes its messages with it.
  * Its `check` refuses an edit when a "prevent errors" message finds something on an object the edit inserted
    or changed. The edit is rolled back and the message names its page, DT and position.
  * The app installs the rules with the settings and again when a check scheme is saved, and installs none
    while no message runs online.
  * The rules run over the whole project. Online checks are opt-in per message, and the cost is bounded by the
    rules the scheme turns on.

## Alternatives considered

* **Messages kept only in memory**: they must survive saving, travel with the project and be filtered later
  (RPT-007), so they are project data.
* **Storing translated message texts**: RPT-001 renders messages in the current dialog language without
  regenerating them; texts are therefore keys with arguments.
* **One check function per class**: the scheme configures single messages, and online checks need single rules;
  a rule per message matches both.

## Consequences

* T5.30 added the checks of the other classes (32 rules). T5.31 adds the message management dialog over
  `check_message` objects, plus the trade filters.
* T5.32 adds online checks, "prevent errors" and the part master data checks in the parts database (whose scheme
  allows only offline and no). The part checks are class 028 of the one catalogue, so schemes, texts and help are
  shared; a project run leaves them out, and `check::run_rules` runs them with the parts database root as the
  messages' parent. A run over chosen objects (`CheckContext::objects`) replaces only their messages.
