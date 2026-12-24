# ADR-0199: The job server and its workers

**Status:** accepted (2026-12-01) · **Spec:** ECC-038, ECC-040, ECS-034, ECS-036, ECS-037, ECA-011, ECA-012, ECA-063
(T11.54); T11.55 to T11.57 build on it · **Builds on:** ADR-0146 (the online services), ADR-0178 (job definitions
and headless runs)

## Context

ADR-0178 runs a job definition in one process: `seized-schematic-cli job run` and the `job watch` folder scanner.
The job server distributes jobs to workers. It keeps a queue with priorities, keeps conflicting jobs apart (mutexes),
names every job uniquely, keeps the results and removes them after a number of days. A worker runs the jobs; it
can live on the server's machine or on another one, in its own process or in the server's.

Two facts constrain the design:

* Jobs run configurator commands, which need the application's state (`AppState`, through the headless `Engine`).
  That lives in `seized-schematic`. `seized-server` depends on core and store only, and should stay that way: the
  server is deployed where no desktop runs.
* The reference's server polls its workers, which listen on ports of their own. That needs a reachable listening
  port on every worker machine, and it makes every worker a second web server to secure.

## Decision

* **The job service is part of `seized-server`** (`jobs.rs`), under the same token authentication as every other
  service (ADR-0146). Its state is two tables in `server.db`: the workers and the jobs (queued, running, succeeded,
  failed, with their log and result folder).
* **Workers connect out to the server and pull.** A worker registers (alias, number of slots, the job definitions
  in its definitions folder), then asks for work when it has a free slot (`take`) and reports each finished job
  (`finish`). Its requests double as its status: the server knows a worker by the time it was last heard from, so
  "the server polls the worker" becomes "the worker reports, and silence is the status". A worker needs no
  listening port; the worker port option of the reference has nothing to configure.
* **A worker reports its definitions; the server schedules by them.** The worker reads the definitions (with
  `seized-io`) and sends each one's file name, name, priority and mutexes. A job is submitted by definition file
  name; only a worker that has the definition takes it. The server so never parses XML, and a definition that a
  worker cannot read is never offered.
* **Scheduling is a pure function in core** (`config_job::next_job`): among the queued jobs this worker may run,
  the highest priority first (highest, high, normal, low), then the oldest; a job whose worker mutex is held by a
  job running on the same worker, or whose global mutex is held by a job running anywhere, waits. Slots are the
  worker's own count. Two workers asking in turn therefore receive one queued job each.
* **Job identity** (ECS-036): the server gives each job a UUID and a timestamp suffix `_yyMMdd_HHmm_ssSSS` in its
  local time. The worker evaluates the definition's name (it may be a formula over the trigger) and appends the
  suffix; the result is the job's name, its result folder's name and its name in the job list. A run outside the
  server (`job run`, `job watch`) names its job the same way with its own clock.
* **Results and retention** (ECC-040): the worker files the job into the definition's output or failed folder (or
  the worker's success and failed folders) under the job's name, as ADR-0178 does, and reports the folder. The
  server deletes jobs that finished more than the clean-up days ago, their log with them and their result folder (since ADR-0311 only below the folders the operator names)
  when it can reach it, at start and every hour. Clean-up days are 1 to 99; anything else is 30, the default. The
  number is written at the end of each job's log.
* **Fragments** (ECS-034) are resolved where the definition is read: `xi:include` (the XInclude namespace) inside
  `actions`, its `href` relative to the including file or an absolute `file:///` URI, the fragment's actions
  inserted in place, includes nested in fragments resolved the same way (a cycle is an error). A definition read
  from text without a file refuses includes.
* **Processes** (ECA-011, ECA-012): `seized-server serve` is the job server; `seized-schematic-cli worker` is a
  worker in its own process, stopped and restarted without the server noticing more than a missing report. The
  joint installation is `seized-schematic-cli job-server`, which runs the server and, with autostart, a worker in
  one process. Each worker slot is a thread with an `Engine` of its own, since the application's state is not
  shared between threads.
* **Runtime options** (ECA-063) are command-line options of these commands: clean-up days, the public and private
  alias URLs (the private one is what a joint worker connects to, the public one what users are shown), the
  worker's slots (1 to 99), definitions folder, success and failed folders, repository folder and autostart. The
  server's configuration file comes with T11.62; HTTPS stays at the reverse proxy (ADR-0146) and is T11.56's
  subject.
* **Running as a service** is a systemd unit around these commands, documented in `docs/job-server.md`.

## Alternatives considered

* **The server pushes jobs to listening workers,** as the reference does. Every worker would need an open port, a
  web server and its own authentication, and a worker behind NAT could not be reached. Pulling needs one outgoing
  connection per worker and the server's existing tokens.
* **The server reads the definitions itself.** It would need `seized-io` and file access to every worker's
  definitions folder, which on another machine it does not have.
* **One process per job instead of slot threads.** Isolation would be stronger, but every job would pay the
  start-up of the application, and nothing in a headless run needs a process of its own.

## Consequences

* `seized-core::config_job` gains priorities, mutexes, the scheduling function, job names and clean-up days;
  `seized-io::job_definition` reads mutexes and includes; `seized-core::cloud` holds the job API's types and
  `seized-cloud` its calls; `seized-schematic::job_worker` is the worker.
* The job server perspective, the job API's triggers and the mail of T11.55 to T11.57 build on the tables and calls
  defined here.
* A worker that disappears mid-job leaves the job running in the table; T11.56 marks such workers unavailable and
  restarts their jobs.

## Amendment (T11.55): triggers and the job API

* **The web service trigger** (ECS-042) is read: `jsonAlias` (default `json`), `outputFolder`, `failedFolder` and
  `port` (1 to 65535; read and checked, but the job server has one address, so it opens no port of its own). A
  worker reports whether a definition has one and its alias.
* **Requests.** `POST /api/v1/jobs/request/{definition}` (with a token) takes `params` (texts), the JSON under the
  alias and a callback `{"href": …}` under `callback` or `portalCallback`. `GET` and `POST` (form) on
  `/jobs/request/{definition}` take the query or the form as parameters, repeated names merged with tabs, and answer
  with the job's progress page; they need no token, and only a definition with a web service trigger answers them:
  giving a definition that trigger is the decision to open it. `/jobs/status/{id}` and `/jobs/{id}/downloads/{n}`
  need no token either: the job's id, a random UUID, is the key to them, so the links work in a browser.
  T11.56 restricts which of these URLs are reachable.
* **The job API** (ECS-044, ECS-045): `POST /jobs/{id}?to=highestPriority` moves a queued job to the head;
  `DELETE /jobs/{id}` removes one that is not running; the status carries the message, the input (parameters,
  callback), the result data, the duration in milliseconds, the downloads and its own link.
* **A run's trigger** (ECS-039): `trigger.fileName` is now the name without extension, with `fullFileName` and
  `fileExtension` beside it; `params` (as a map and each as `params.<key>`), the JSON under its alias as text,
  `jobName`, `failedFolder` and `additionalResultsDir` (a `results` folder in the job's folder) join them, each also
  in its getter form (`trigger.getFullFileName`). Folders end with a separator. `outputFolder` stays where the job's
  data is collected (ADR-0178).
* **The job's commands** (ECU-086) run on the worker and reach the server at once: `jobserver.set_progress_message`,
  `jobserver.put_result` (JSON, else text) and `jobserver.mark_file_for_download` (a URL as it is; a file outside the
  job's folder copied into it). The worker reports them while the job runs and once more when it ends.
* **JSON into a parameter** (ECU-081, ECA-034): `config.write_json(json[, component][, parameter])` writes a job's
  JSON into a Map, OrderedMap, BidiMap or List parameter; the parameter defaults to the model variable
  `config_model.job_json_parameter`, the component to the model's one top-level component. Object keys come
  sorted: the JSON reader keeps no order.
* **Callbacks** (ECS-046) are POSTed with the job's status once it finished (since ADR-0294 only to the addresses the
  operator names), from a thread of their own; the answer
  is ignored.
* **Static method actions** (`Class:method`) of a job definition now run the class's or command's method
  (ADR-0181), instead of being refused.

## Amendment (T11.56): monitoring, the administration page and security

* **A worker's status is its silence** (ECC-042): it reports every second, busy or not, and is `unavailable` once
  silent for longer than `UNAVAILABLE_AFTER_SECS` (4 s: one report and three retries a second apart); else `idle`,
  `working`, or `full` when every slot is busy. The jobs of an unavailable worker are queued again and start from
  their first step, with a warning in the log.
* **Stopping** (ECC-041): `POST /jobs/{id}/stop` marks a running job; the worker learns of it in its next round
  (`GET /jobs/workers/{id}/stops`), the run ends before its next action, and the server queues the job again from
  its first step instead of counting it failed.
* **Queue moves** (ECC-044): `?to=highestPriority` (the head), `nextHighest` (below the jobs of highest priority
  already queued) and `lowest` (the end). A running job is never touched.
* **Definitions** (ECC-043): a worker reports every file of its definitions folder with a SHA-256 digest of its
  content, the details its expanded view shows (model, incoming, output and failed folders, status page), the HTML
  of its status page, or the error that keeps it from reading. The server compares same-named definitions
  (`config_job::consistency`): the first readable one is the reference, a different digest is yellow, an error red
  and logged as an error; an unreadable definition takes no jobs.
* **The log** (ECC-045) is a table in `server.db`: server start (`startstop`), registrations (`detail`), definition
  errors, finished jobs, stopped and requeued jobs, with their severity; `GET /jobs/log`.
* **The administration page** `/jobs/admin` (ECC-041 to ECC-045, ECT-037) is one static page in the server: it asks
  for a token, keeps it in the browser session, and reads the API with it, so the token never appears in a URL. It
  shows the workers with their status and definitions (markers, details), the jobs with filters, page size and
  their actions (queue moves, stop, delete, progress page, log), and the log with its severity colours, severity
  checkboxes and today/all switch. The desktop opens it in the browser (`JobServerOpen`): the same view in both,
  as ECC-042 asks, without a second implementation in egui.
* **Custom status pages** (ECS-049): `<custom><statusPage value="…"/></custom>` before the actions, relative to the
  repository folder (an absolute path is refused). The worker sends the page's HTML; the server fills `{{id}}`,
  `{{name}}`, `{{state}}`, `{{message}}`, `{{downloads}}` and `{{result}}` (escaped) into it.
* **The repository folder** (ECA-030) is a worker option: the base of the definitions' relative folders, models and
  status pages; without it, each definition's own folder.
* **File triggers on the worker** (ECT-037): each round, the worker submits a job for every ready file of its
  definitions' incoming folders, once per file, so a dropped file becomes a job in the server's list.
* **The desktop's worker** (ECA-030): the settings page *Job server* holds the server address, autostart, the
  definitions, repository, success and failed folders and the parallel jobs; `JobWorkerStart` and `JobWorkerStop`
  start and stop it, autostart starts it with the program, and its settings refuse changes while it runs. The token
  comes from `SEIZED_TOKEN` in the environment, never from a settings file.
* **Security** (ECC-046): the URLs fall into three groups (`config_job::UrlGroup`): `create`
  (`/jobs/request/…`, `/api/v1/jobs/request/…`), `status` (`/jobs/status/…`, `/jobs/{id}/downloads/…`) and
  `admin` (everything else). A reverse proxy opens the groups a deployment needs; the server can also answer only
  some of them itself (`--expose create,status`), denying the rest with 403. HTTPS stays at the proxy (ADR-0146),
  so the reference's key store settings have no counterpart.

## Amendment (T14.26): the job server in the program, cancelled jobs, HTTPS

This replaces three points of the amendment above: the desktop only opening the page, a stopped job being the only
way to end one, and HTTPS being left to the proxy.

* **The view in the program** (ECC-030, ECC-042): the panel *Job server* and the perspective *Configurator Job
  Server* show workers, jobs and logs over the same API as the page. A thread of its own talks to the server, so a
  slow server never holds up the window. The token is typed there and kept for the session, or comes from
  `SEIZED_TOKEN`; it is in no settings file.
* **Cancelled** (ECC-044) is a state of its own: `POST /jobs/{id}/cancel` ends a queued job at once and a running one
  before its next action, and it is not queued again. *Stop* keeps its meaning.
* **Names and notes** (ECC-044): a queued job is called after its trigger file, or after the request's `queuedName`,
  and gets the definition's name with the time once it runs. `PUT /jobs/{id}/note` keeps a free text.
* **Differences** (ECC-043): the server compares the details of same-named definitions one by one and names the
  reference's value for each that differs (`expected`), and gives a link for each folder in the network (`links`).
* **Logs** (ECC-045): each line of a job's log has a severity (`config_job::line_severity`), so a job's log is
  coloured and filtered as the server's, in a window of its own. The server's log is grouped by age (`LogAge`).
* **HTTPS** (ECA-013): the server answers on a second address with the certificate of a PKCS#12 key store, read by
  `p12-keystore` and served by `rustls` with `ring`, both without C libraries of the system. The plain address stays
  for the workers of the same computer. The password comes from the environment or a file, never from an option,
  which the list of processes would show; `job-server` also takes store and password from the settings, where the
  password is encrypted (ADR-0183). A reverse proxy remains the choice when it must also limit the addresses.

## Amendment (2026-12-24, T14.30)

The administration page is opened with the account; an access token still does
([ADR-0303](0303-pages-in-the-browser.md)).
