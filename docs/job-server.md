# The job server

The job server runs job definitions (`.jmx`, [`ADR-0178`](adr/0178-job-definitions.md)) for
others: jobs are queued on the server and run by workers. The design is in
[ADR-0199](adr/0199-job-server.md).

## Pieces

| Piece | Command | What it does |
|---|---|---|
| Job server | `seized-server serve --data DIR` | Keeps the queue, the workers and the finished jobs in `DIR/server.db`; removes finished jobs after the clean-up days |
| Worker | `seized-schematic-cli worker …` | Registers with the server and the definitions of its folder, takes jobs while a slot is free and runs each on an engine of its own |
| Both in one process | `seized-schematic-cli job-server … --autostart` | The server and a worker together: stopping one stops both |

A worker connects to the server; the server never connects to a worker, so a worker needs no open port. Server and
worker in separate processes are stopped and started independently: a worker that is away keeps nothing from the
server, and its jobs stay queued for any other worker that has their definition.

Every request carries a token of an account of the server's organization (`seized-server init` prints the first
one; ADR-0146). Give it with `--token`, or better in the environment as `SEIZED_TOKEN`, so it does not show in the
process list.

## Options

| Option | Of | Meaning |
|---|---|---|
| `--data DIR` | server | The data directory |
| `--addr HOST:PORT` | server | Where the server listens (`127.0.0.1:8650` for `serve`, `127.0.0.1:8686` for `job-server`) |
| `--cleanup-days N` | server | Days finished jobs, their logs and result folders are kept: 1 to 99, anything else 30 |
| `--results [ORG=]DIR` | server | A folder job results lie below, of the organization named; may be given more than once. A server with one company organization needs no name. Downloads are offered and old results removed only there. The joint process adds `--success` and `--failed` itself |
| `--callback URL` | server | An address finished jobs' callbacks may go to, as `https://HOST[:PORT]`; may be given more than once. None are sent elsewhere |
| `--https-addr HOST:PORT` | server | Where the server answers over HTTPS too; the plain address stays |
| `--key-store FILE` | server | The PKCS#12 key store (`.p12`, `.pfx`) with the certificate, its chain and its private key. `job-server` takes it from the settings when it is left out |
| `--key-store-password-file FILE` | server | A file whose first line is the key store's password; else `SEIZED_KEY_STORE_PASSWORD` in the environment |
| `--public-alias URL` | job-server | The address users reach the server at (shown at start); behind a reverse proxy, the proxy's |
| `--private-alias URL` | job-server | The address the joint worker connects to; else the server's own |
| `--server URL` | worker | The job server (its private alias) |
| `--alias NAME` | worker | The name the server lists the worker under; this computer's name by default |
| `--slots N` | worker | Jobs run at once: 1 to 99 (1 for work that cannot run in parallel) |
| `--jobs DIR` | worker | The job definitions folder; a share works |
| `--success DIR`, `--failed DIR` | worker | Where jobs without a file trigger are filed |
| `--config DIR` | worker | The configuration folder of the worker's engines, apart from the user's |
| `--autostart` | job-server | Starts the worker in the same process |

## HTTPS

The certificate and its private key come from one key store file. With the usual tools:

1. Make a key and a request for a certificate; the names are the ones people reach the job server under:
   `openssl req -new -newkey rsa:3072 -nodes -keyout jobs.key -out jobs.csr -subj "/CN=jobs.example.com" -addext
   "subjectAltName=DNS:jobs.example.com"`.
2. Have the request (`jobs.csr`) signed by your certificate authority. It returns the certificate and its chain.
3. Put them into a key store: `openssl pkcs12 -export -inkey jobs.key -in jobs.crt -certfile chain.crt -out
   jobs.p12`. A store made with Java's `keytool` works too when its type is PKCS12.
4. Start the server with `--https-addr 0.0.0.0:8443 --key-store jobs.p12` and the password in
   `SEIZED_KEY_STORE_PASSWORD` or a file only the server's account can read. For `job-server` both can stand in the
   settings instead, page *Job server*, *HTTPS support*; the password is stored encrypted there, so the server needs
   the same key (`SEIZED_CONFIG_KEY`, [ADR-0183](adr/0183-data-and-media-sources.md)).

Leave `--addr` at `127.0.0.1`: workers on the same computer use it, and only the encrypted address is open to others.
A new certificate counts from the next start.

## Jobs

* `seized-schematic-cli job submit feed.jmx --server URL` queues a job of the definition `feed.jmx`, which a
  registered worker must have; `job list --server URL` lists the jobs, newest first.
* A job's name is the definition's name followed by `_yyMMdd_HHmm_ssSSS`, the time it was queued in the server's
  local time; its id is a UUID. The result folder carries the name.
* `{"params": …}` of a request may hold `queuedName`: the name the job has while it waits. A job of a file trigger
  has the file's name then; once it runs, each has the definition's name with the time.
* `priority="highest|high|low"` on the definition takes a job from the queue earlier or later than the normal ones.
* `workerMutex="name"` keeps jobs of that mutex from running at the same time on one worker (for something a worker
  owns, such as an electrical CAD adapter); `globalMutex="name"` keeps them apart on all workers (for something
  shared, such as a database).
* A definition can be split into fragments: `<xi:include href="parts/update.xml"/>` with
  `xmlns:xi="http://www.w3.org/2001/XInclude"` on the include or the root, inside `actions`, anywhere and any number
  of times. `href` is relative to the including file, or an absolute `file:///` URI.
* Each job's log ends with how many days its results are kept.

## Finding a fault in a worker

A job's log is the first place: `/jobs/admin`, *Logs*, with the details shown. To follow the program itself, attach a
debugger from outside; the program needs no option and opens no port for it. On Linux, `gdbserver 127.0.0.1:5005
--attach $(pidof seized-schematic-cli)` on the server and `target remote` through an SSH tunnel; on Windows, *Attach to
process* of the debugger. The port of the service is `--addr`; files a job needs only while it runs go to the system's
folder for temporary files (`TMPDIR` on Linux and macOS, `TEMP` on Windows).

## Requests and the job API

* `POST /api/v1/jobs/request/feed.jmx` with a token and `{"params": {…}, "json": {…}, "callback": {"href":
  "https://…"}}` queues a job; the JSON key is the definition's `jsonAlias` when it renames it. The answer is the job
  with its id; poll `GET /api/v1/jobs/{id}` until its state is `succeeded`, `failed` or
  `cancelled`.
* `POST /api/v1/jobs/{id}?to=highestPriority` moves a queued job to the head of the queue; `DELETE
  /api/v1/jobs/{id}` removes a job that is not running. `POST /api/v1/jobs/{id}/cancel` ends a job for good (a
  running one before its next action), `PUT /api/v1/jobs/{id}/note` with a JSON string keeps a text with it, and `GET
  /api/v1/jobs/{id}/log` gives its log with the severity of each line.
* A definition with a web service trigger can also be started without a token, by a URL
  (`/jobs/request/feed.jmx?customer=Acme`) or an HTML form posting to it; repeated names are merged with tabs. The
  answer is the job's progress page, `/jobs/status/{id}`.
* A job publishes files with `jobserver.mark_file_for_download`; `GET /api/v1/jobs/{id}/downloads` lists them and
  each link downloads one. `jobserver.set_progress_message` and `jobserver.put_result` set what the status shows.
* `config.write_json(trigger.json)` writes the request's JSON into the Map parameter that the model variable
  `config_model.job_json_parameter` names, on the model's top-level component (or the component and parameter
  given).
* A callback receives the finished job's status as a POST. Its address must be one the server was started with
  (`--callback https://erp.example.com`: scheme, host and port, any path below); a request naming another is refused
  with 403. Redirects are not followed.

The web service trigger in a definition:

```xml
<webServiceTrigger>
  <jsonAlias value="order"/>
  <outputFolder value="out"/>
  <failedFolder value="failed"/>
  <port value="8686"/>
</webServiceTrigger>
```

Anyone who can reach the server can start a definition that has this trigger: give it only to definitions meant to
be public, and keep the server behind the reverse proxy.

## Administration and monitoring

* **`/jobs/admin`** shows the workers, the jobs and the log; it asks for a token once per browser session. The
  desktop has the same in its *Job server* panel and its perspective *Configurator Job Server*.
  * **Workers**: status (`idle`, `working`, `full`, `unavailable` once silent for four seconds), alias, running jobs
    and the definitions; a definition whose content differs from the same-named one of the first worker is yellow,
    one that does not read is red (with its error). Expand a definition for its model, folders, status page and
    triggers; a value that differs is marked, and its tooltip has the expected one. Folders in the network are links.
  * **Jobs**: newest first, filtered by status, priority, name, definition and worker, 10 to 100 a page. A queued job moves to the head
    (*Highest*), below the jobs of highest priority (*Next highest*) or to the end (*Lowest*); a running job is
    stopped (*Stop*: it ends before its next action and starts again from its first step) or cancelled (*Cancel*: it
    ends for good); a job not running is deleted. *Note* keeps a text with a job. The footer shows how many days finished jobs are kept.
  * **Logs**: newest first; information black, start and stop green, errors red, warnings orange, details grey;
    each severity can be hidden, and *Today's* or *All logs* chosen, grouped by age. *Log* of a job opens a window with
    that job's log.
* A worker that falls silent loses its running jobs: they are queued again and start from their first step.
* A definition can have its own status page: `<custom><statusPage value="pages/status.html"/></custom>` before the
  actions, relative to the repository folder. In it, `{{id}}`, `{{name}}`, `{{state}}`, `{{message}}`,
  `{{downloads}}` and `{{result}}` are replaced. Its scripts run apart from the server's own pages (a sandbox): they
  cannot fetch from the server or keep anything in the browser, so reload the page for a new state.
* A worker submits a job for each file arriving in the incoming folder of a definition with a file trigger.
* `--repository DIR` on a worker is the base of the definitions' relative folders, models and status pages; with a
  share, every worker resolves the same paths.

## The worker in the desktop

The settings page *Job server* holds the server's address, whether the worker starts with the program, the
definitions, repository, success and failed folders and the parallel jobs. *Start worker* and *Stop worker* start
and stop it; the token is the one typed in the *Job server* panel, else
`SEIZED_TOKEN` in the environment. While the worker runs, its settings cannot be
changed: stop it first (it stops once its running jobs are done).

## Security

A worker is trusted: it reports which definitions anyone may start, the HTML of their status pages and where its
results lie. So its token must be of a member with the role *Worker*, in a company organization
([ADR-0311](adr/0311-job-results-and-workers.md)); any other is refused. The server offers downloads from, and cleans up, only folders below the ones it was started with:
name with `--results` every folder the definitions file into (their `outputFolder` and `failedFolder` too). Name
folders that hold nothing but results, never one that contains the data directory. A job filed elsewhere runs as
before, but its files are not offered, its folder stays, and the server's log says so.

A request names the address its callback goes to, and a definition with a web service trigger takes requests from
anyone. So the server sends callbacks only to the addresses named with `--callback`
([ADR-0294](adr/0294-job-callbacks.md)); without the option, to none.

A token with an end creates only tokens that end no later, so nobody extends their own access with it. To renew one,
create the new token with a token that lasts longer.

The server's URLs fall into three groups:

| Group | Paths | Needed for |
|---|---|---|
| `create` | `/jobs/request/…`, `/api/v1/jobs/request/…` | Starting jobs by URL, form or REST |
| `status` | `/jobs/status/…`, `/jobs/{id}/downloads/…` | Progress pages and downloads (reached by a job's id) |
| `admin` | everything else | The administration page, the API, the workers' calls |

Expose only what a deployment needs, at the reverse proxy, and limit `admin` to the machines or people that
administer the server. The server can also answer only some groups itself: `--expose create,status` denies the
rest with 403. A sample nginx configuration opening job creation and status pages to everyone and the rest to the
office network only (HTTPS at the proxy):

```nginx
server {
    listen 443 ssl;
    server_name jobs.example.com;
    ssl_certificate     /etc/ssl/jobs.example.com.crt;
    ssl_certificate_key /etc/ssl/jobs.example.com.key;

    location /jobs/request/        { proxy_pass http://127.0.0.1:8686; }
    location /api/v1/jobs/request/ { proxy_pass http://127.0.0.1:8686; }
    location /jobs/status/         { proxy_pass http://127.0.0.1:8686; }
    location ~ ^/jobs/[^/]+/downloads/ { proxy_pass http://127.0.0.1:8686; }
    location / {
        allow 10.0.0.0/8;
        deny all;
        proxy_pass http://127.0.0.1:8686;
    }
}
```

## Mails

* A definition names who hears of its jobs: `successMailRecipients="ops@example.com"` and
  `failedMailRecipients="ops@example.com, lead@example.com"` on `jobdefinition`.
* The server sends them only when told to: `--mail-on-success`, `--mail-on-failure`, the sender `--mail-from`, and
  `--mail-templates DIR` with `success.subject`, `success.html`, `failure.subject` and `failure.html` (each
  optional; `{{name}}`, `{{state}}`, `{{folder}}` and `{{log}}` are replaced).
* Mails wait in the server's outbox until the operator's relay takes them:
  `seized-server mails --data DIR --relay "/usr/sbin/sendmail -t"` (a cron job or a systemd timer). A mail the relay
  refuses stays for the next run.
* In the program and in jobs, `config.send_mail` sends an HTML mail with attachments through the command of the
  setting *Mail relay command*.

## Running as a service

`seized-server service install` registers the job server as a service on Linux, macOS and Windows
([deployment.md](deployment.md)). The joint process as a systemd unit, with the token in an environment file readable only by the service user:

```ini
# /etc/systemd/system/seized-job-server.service
[Unit]
Description=Seized Schematic job server and worker
After=network-online.target
Wants=network-online.target

[Service]
User=seized
EnvironmentFile=/etc/seized/job-server.env
ExecStart=/opt/seized/bin/seized-schematic-cli job-server \
    --data /var/lib/seized/server --addr 127.0.0.1:8686 --cleanup-days 30 \
    --public-alias https://jobs.example.com --autostart \
    --jobs /srv/seized/jobs --success /srv/seized/results/ok --failed /srv/seized/results/failed \
    --config /var/lib/seized/worker-config --slots 2
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

```ini
# /etc/seized/job-server.env (chmod 600)
SEIZED_TOKEN=…
```

`systemctl enable --now seized-job-server`. For separate processes, make one unit with `seized-server serve --results …` and
one per worker with `seized-schematic-cli worker --server …`. The server speaks plain HTTP: put a TLS-terminating
reverse proxy in front of it whenever it is reached from other machines, and give that address as the public alias.
