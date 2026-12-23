# ADR-0178: Job definitions and headless runs

**Status:** accepted (2026-11-24) · **Spec:** ECS-033, ECS-035, ECS-040, ECS-041, ECS-048, ECC-039, ECA-010 (T11.8) ·
**Builds on:** ADR-0172 (model store), ADR-0174 (formulas), ADR-0176 (commands)

## Context

A job definition (`.jmx`) is an XML file that tells a worker to open a model and run a list of actions, without a
user. A job is started by:

* a file arriving in an incoming folder (the file trigger);
* a web call (the web service trigger);
* being dropped into a job server's definitions folder.

Its results go to an output folder on success and to a failed folder on error (ECS-040, ECS-041). Actions run
strictly in document order (ECS-048). The full job server has workers, mutexes, mail, priorities and a web API. That
comes in T11.50–T11.57. T11.8 builds the definition, a headless run, and a local watcher.

## Decision

* **The definition is read in `seized-io` into a core `config_job::Job`.**
  * The job holds its name, model, priority, `continueOnError`, file trigger and actions. The core also owns filter
    matching, arrival order and the trigger variables.
  * The file must begin with an XML declaration, and a byte-order mark is refused (ECS-033, ECC-039).
  * Commented-out actions disappear with the XML comments.
  * Nested `actions` blocks are flattened in document order.
  * Elements of the full server (the web service trigger, `custom`, XInclude fragments) are read and refused with a
    message naming the task that brings them. They are not silently ignored, because a job that quietly does less
    than its definition says is worse than one that does not start.
* **Formulas see the trigger.** `name`, `model` and the actions' `arguments` are formulas when they start with `=`.
  * The variables are `trigger.filePath`, `trigger.fileName`, `trigger.currentJobId` and `trigger.outputFolder`.
  * The formula context gets an optional variable table for them.
  * `trigger.outputFolder` is ours. Actions need somewhere to write the data the output folder receives, and the
    spec names no variable for it.
  * `arguments` is a comma-separated list or a `List{…}`. A list without `=` is read the same way, since both forms
    appear in the spec.
* **A run opens the model, runs the actions in order, and files the result.**
  * The model path is relative to the definition's folder. The repository folder comes with the job server.
  * Each action is a configurator command (ADR-0176) called with its evaluated arguments. `this` is the model root,
    since no component is selected.
  * Static methods (`Class:method`) need the scripting API and fail the action with a message.
  * The first failing action ends the run unless `continueOnError` is true.
  * The job's folder `<output or failed>/<job name>` then receives:
    * the definition;
    * the trigger file, moved out of the incoming folder so it is never processed twice;
    * a `job.log` with each action's outcome.
  * On failure without a failed folder the data goes to the output folder (ECS-041). With neither folder, nothing is
    kept.
  * The model is not saved implicitly. A job saves it with `config.save` when it means to.
* **The watcher scans; it does not subscribe.**
  * `seized-schematic-cli job watch <folder>` scans a definitions folder every two seconds, and once with `--once`.
    * A definition without a file trigger runs once and is moved into its result folder (ECA-010).
    * A definition with a file trigger processes the matching files of its incoming folder, oldest modification
      time first and then by name (ECC-039).
  * Hidden files (a leading dot, or the hidden attribute on Windows) are skipped. So are files another process holds
    open or locked: an exclusive `try_lock` must succeed (ECS-040). Polling needs no new dependency, and it behaves
    the same on network shares, where file-system notifications are unreliable.
  * `seized-schematic-cli job run <definition> [--file <incoming file>]` runs one job directly.

## Alternatives considered

* **File-system notifications (`notify`).** They would add a dependency and platform-specific behaviour. UNC shares,
  which the spec explicitly allows, often deliver no events, so a poll would be needed as a fallback anyway.
* **Saving the model after every job.** This would change the model file under every job, including jobs that only
  export, and it would hide the difference between a job that saves and one that does not.

## Amendment (T11.54)

* Fragments (`xi:include`) are no longer refused: they are read where the definition is read
  (`seized_io::job_definition::parse_file`), as ADR-0199 describes. The web service trigger is read since T11.55
  (ADR-0199); `custom` is refused.
* A job's name is the definition's name followed by `_yyMMdd_HHmm_ssSSS` (ECS-036) for every run, `job run` and
  `job watch` included, so result folders of repeated runs no longer need numbering.
* The definition's `workerMutex` and `globalMutex` are read; the job server (ADR-0199) acts on them.
