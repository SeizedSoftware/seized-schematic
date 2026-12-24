# The seat server and the module policy

Seized Schematic has no licences to buy and no keys. Every module is available to everyone, and a company that wants
nothing else needs nothing on this page. It is for organizations that want to say who uses which module, share a number of
seats, or see what is used. Decisions: [ADR-0307](adr/0307-seat-server-and-modules.md) and
[ADR-0308](adr/0308-seat-usage-log-and-reports.md).

This is an aid for people who keep to it, not a protection: the program is open source, and the server takes the program's
word for the user and the computer.

## Without a server: the module policy

A file `modules.toml` beside the program, or in the configuration folder, limits the modules of an installation:

```toml
# Everything but these:
disabled = ["panel3d", "generator"]
# Or only these (the base "schematics" always belongs to them):
# enabled = ["harness", "language_de"]
```

The parameter `/License:FILE` names another file. A policy that cannot be read stops the program with the reason. The
modules are:

| Key | Module |
|---|---|
| `schematics` | Schematic design, which every installation needs |
| `fluid_power` | Fluid power |
| `preplanning` | Pre-planning and P&I diagrams |
| `panel3d` | 3D panel layout |
| `harness` | Wire harness design |
| `configurator` | Rule-based configurator |
| `generator` | Project generator and production |
| `text_generation`, `form_editor`, `job_server`, `schematic_generation`, `layout3d_generation`, `scripting` | The features of [deployment.md](deployment.md) |
| `agents` | AI agents and assistant |
| `language_de` | German user interface; English belongs to the base |

Without a module its commands are gone. Projects with its data still open, and the data can be looked at.

## Setting up a seat server

One computer that is always on, best a server of its own. Windows, Linux and macOS work.

```
seized-server seats init --data /srv/seats
seized-server seats install --data /srv/seats --addr 0.0.0.0:8660 \
    --key-store /etc/seats/server.p12 --key-store-password-file /etc/seats/server.pass
```

`init` prints the administrator's password once. `seats password --data DIR` makes a new one while the server is
stopped. `seats serve` runs the server without installing a service.

Without `--addr` the server answers on its own computer only. **With a certificate** (a PKCS#12 key store) it speaks
HTTPS, and its address begins with `https://`. Without one it speaks HTTP: programs can use it, but no password is taken
from another computer. The administration then only works at the server itself, and accounts of the seat server and a
standby server do not work. TLS 1.2 and 1.3 are supported.

The administration opens with *Tools > System > Seat server administration…*, or by itself with
`seized-schematic --seat-administration`; `--seat-monitor` shows only the monitor. The setup for Windows can put both
on the desktop.

1. **Properties** hold the limits for everybody, how many of each module there are, and accounts for people whom the
   server's directory does not know.
2. **Module bundles**: a *static* bundle sets its modules aside, a *variable* one takes them from what is left when it is
   started, all or none. The default bundle has everything.
3. **Rights management** says who may use and borrow a bundle. Whom one entry does not permit it may not, whatever
   another one allows. To have everybody start with a bundle of yours, set *Everyone* to *Not permitted* at the default
   bundle.
4. **Apply** keeps your changes, **Update service** has the service use them.

## Workstations

Name the server once for the whole company in the settings (*Company > General > Seat server*), as `name:port` or
`https://name:port`. Each workstation asks for a bundle at its first start. *Always use this bundle, without asking* skips
this from then on. One computer alone connects under *Tools > System > Seats…*. The same window opens when Shift is
held while the program starts.

| Parameter | Effect |
|---|---|
| `/Variant:NAME` | Start with bundle NAME |
| `/User:NAME /Password:TEXT` | Sign in with an account of the seat server |
| `/License:FILE` | Use this module policy |
| `/NoLicenseDialog` | Ask nothing: the last bundle, or none |
| `/RequestOfflineLicense:FILE`, `/OfflineLicense:FILE` | Write a request file for 30 days, load the confirmation file |
| `/ReturnLicense` | Return the borrowed seat |

`/Auto`, the command-line tool, workers, the web configurator and agents ask nothing either.

### Borrowing

A borrowed seat works without the server until its period ends. With a connection: *Seats…*, choose a bundle, *Borrow*.
Without one:

1. At the workstation: *Borrow without a connection > Write request file…*
2. At the seat server: *Properties > Confirm a request file…*, choose bundle and days, and save the confirmation file.
3. At the workstation: *Load confirmation file…*. A file works once, at the computer that asked.

*Extend from today* and *Return the seat* need a connection. A seat cannot be borrowed in a remote desktop session.

## Ports and firewall

At most three ports, all TCP and inbound at the computer that answers:

| Port | Answers | Asked by | Option |
|---|---|---|---|
| 8660 | Both servers | Workstations, administration, monitor | `seats serve --addr` |
| 8661 | The standby server | The primary server | `seats serve --standby-addr` |
| 8662 | The reporting service | Whoever makes reports | `seats reports --addr` |

Two servers that stand in for each other also ask each other on 8660. On Windows, in a PowerShell with administrator
rights, at each computer the lines for the ports that answer there:

```powershell
$profiles = "Domain,Private"
New-NetFirewallRule -DisplayName "Seats 8660" -Direction Inbound -Protocol TCP -LocalPort 8660 -Profile $profiles -Action Allow
New-NetFirewallRule -DisplayName "Seats standby 8661" -Direction Inbound -Protocol TCP -LocalPort 8661 -Profile $profiles -Action Allow
New-NetFirewallRule -DisplayName "Seats reports 8662" -Direction Inbound -Protocol TCP -LocalPort 8662 -Profile $profiles -Action Allow
# Where outgoing connections are closed, at the computer that asks:
New-NetFirewallRule -DisplayName "Seats 8660 out" -Direction Outbound -Protocol TCP -RemotePort 8660 -Profile $profiles -Action Allow
```

By hand: *Windows Defender Firewall > Advanced settings > Inbound Rules > New Rule… > Port > TCP*, the port, *Allow the
connection*, *Domain* and *Private*. A rule for the program `seized-server.exe` works instead. On Linux with firewalld:
`firewall-cmd --permanent --add-port=8660/tcp` and `firewall-cmd --reload`.

When a workstation gets no answer, log what the firewall drops (`Set-NetFirewallProfile -LogBlocked True`) and look in
`%SystemRoot%\System32\LogFiles\Firewall\pfirewall.log` for `DROP` with the address of the workstation and the port.

## A standby server

Two computers with the same version, each with a certificate the other one trusts, and addresses that do not change. Set up
the primary server first.

1. On the second computer: `seized-server seats init --data DIR --standby`, then `seats install` with `--addr`,
   `--standby-addr 0.0.0.0:8661` and the key store.
2. In the primary server's administration, *Failover > Copy* takes the pairing code.
3. In the standby server's administration enter the primary server's address and the code, *Test connection*, *Connect
   to the primary server*.
4. In the primary server's administration enter the standby server's address (`https://name:8661`), *Test connection*,
   *Switch on*, **Apply**, **Update service**. The monitor shows both as connected.

When the primary server fails, workstations go on at the standby server by themselves. It may stand in for 7 days, and
only within 30 days after it last heard of the primary server. When it has stood in for a day or longer, it is locked
for 24 hours after the primary server is back.

*Switch off* pauses this. *Switch off and sign out from the standby server* comes before another computer takes its
place: afterwards the old pairing code opens nothing.

## Updates

1. Update the workstations first. The server and the programs tell each other when they do not fit together.
2. One server: stop the service, install the new version, start it. Programs go on: the server keeps loans, and a
   program takes its seat again when the server is back. `seats upgrade --data DIR` converts the data without starting.
3. With a standby server: look at the monitor of both, stop the primary service, see the programs at the standby server,
   update and start the primary one, then stop, update and start the standby server.

Copy the data directory before an update. A version cannot read the data of a newer one.

## Usage log and reports

The server logs, in UTC, when seats were taken, returned, borrowed and refused: a file for each day with events, kept for 30
days unless you choose otherwise under *Event log*. It names people and computers; check what your company has agreed on
with its staff.

The reporting service gives out the log on a port of its own, with the administrator's password:

```
seized-server seats install --reports --data /srv/seats --addr 0.0.0.0:8662 --key-store … --key-store-password-file …
```

A report needs an *output definition*. *Create report… > Write a sample…* in the administration or the monitor
writes one to begin with. On a schedule, for example each day after 2:00:

```
seized-server seats report --data /srv/seats --definition usage.xml --last-full-days 1 --silent
seized-schematic-cli seats report --server https://seats.example.com:8662 --password-file admin.pass \
    --definition usage.xml --last-full-days 1 --time-zone Computer
```

| Parameter | Meaning |
|---|---|
| `--definition FILE` | The output definition |
| `--last-full-days N` | The last N days from 00:00:00 to 23:59:59, whatever the time is now |
| `--last-days N`, `--last-hours N` | Counted back from now |
| `--from`, `--to` | `DD.MM.YYYY HH:MM:SS`, both included; one of the three above wins over them |
| `--time-zone` | `UTC` (default) or `Computer`, for the period and the times in the file |
| `--language` | For names of days and months: `1031`, `de-DE`, `de` |
| `--read-directly DIR` | Read the daily files of a folder instead of asking the service |
| `--silent` | Say nothing on success |

The names are case-sensitive. `seized-schematic-cli seats monitor --server ADDRESS [--by bundle|user]` prints what is in
use now.

### The output definition

```xml
<logfile name="seats-{from:%Y-%m-%d}" extension="csv" directory="" encoding="utf8"
         separator="semicolon" dateformat="%Y-%m-%d" timeformat="%H:%M:%S">
  <head linespacing="1"><line>Seats of {server}</line></head>
  <list value="action">
    <time header="Time" format="%d.%m.%Y %H:%M"/>
    <username header="User"/>
    <computer header="Computer" value="^WS-XY-3$"/>
    <action header="Action"/>
  </list>
</logfile>
```

* `encoding` is `utf16` (default) or `utf8`; `separator` is `tab` (default), `comma` or `semicolon`. Without a
  `directory` the report goes beside the definition.
* `head` has lines of text; `linespacing` is the number of empty lines after them.
* `list` has a line for each event. `summary` (your bundles) and `defaultsummary` (the default bundle) have the counts
  after each event. With `value="action_complete"` what nobody used is listed too. Lists and summaries do not go
  together.
* Each column has a `header`, a `value` and a `format` for times. `value` filters: `all`, a regular expression, or for
  numbers a list such as `0;2-4`. The headers come from the first block; give all blocks the same columns.

| Columns | In |
|---|---|
| `username`, `userid`, `computer`, `loggedtime`, `action`, `state`, `reason`, `expiry` | lists |
| `totalissued`, `totalinuse`, `totalborrowissued`, `totalborrowed`, `totalfree` | summaries |
| `time`, `bundle`, `bundleid`, `module`, `eventid`, `changing`, `server` | both |

`userid` 0 is the server. `eventid` starts at 1 each day. `changing` is 1 when the event changed a count, and 0 for a
second program at the same seat. A total that cannot be told is `-`, such as the one of a static bundle without the
column `module`.

Macros in names and text: `{from:FORMAT}`, `{to:FORMAT}` and `{now:FORMAT}` for the period and the moment of the
report, `{date}`, `{time}`, `{zone}`, `{server}`, `{version}`, `{scopeend}`, `{creator}`, `{user}` and `{domain}`. FORMAT
has the usual letters: `%Y %y %m %d %H %I %M %S %p %j %U %W %w %a %A %b %B %c %x %X %Z`.
