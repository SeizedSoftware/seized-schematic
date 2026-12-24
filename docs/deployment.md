# Deploying Seized Schematic

How to install Seized Schematic for one user, for a team sharing models, and as a job server, and how to update,
back up, repair and reinstall an installation. Decisions: [ADR-0200](adr/0200-deployment-features-and-configuration-archive.md)
(variants, feature modules, folder layout, configuration archive), [ADR-0182](adr/0182-startup-configuration.md)
(the startup file), [ADR-0199](adr/0199-job-server.md) (the job server),
[ADR-0226](adr/0226-packages-and-releases.md) (packages), [ADR-0227](adr/0227-server-as-a-service.md) (services),
[ADR-0228](adr/0228-release-list-and-updates.md) (updates). Startup options: [startup.md](startup.md).

**There are no installers or packages yet** (T14.5 of [the Phase 14 plan](plan/phase-14.md) builds them). Until then an
installation is a folder with the programs built from source: `cargo build --release` writes `seized-schematic`,
`seized-schematic-cli` and `seized-server` to `target/release/`. Where this guide says "installation", it means that
folder.

## Prerequisites

* Windows 10 (1809) or newer, macOS 13 or newer on Apple silicon, or Linux with the C library 2.35 or newer (Ubuntu
  22.04 and later), on a 64-bit computer. What a release was tested on is in its compatibility table: *Help > Updates
  and add-ons > Compatibility*, or `compatibility.toml` beside the programs.
* A graphics driver for Direct3D 12, Vulkan, Metal or OpenGL; without a graphics card the processor draws (on Linux
  through Mesa's software drivers, which the packages recommend). Nothing else has to be installed first: the
  packages bring the C runtime on Windows, and the Linux packages name the libraries they need.
* Recommended for 3D panels and wire harnesses: a graphics card with 4 GB of its own memory, 16 GB of memory, a
  processor no older than three years.
* For the server, production guidance and shared files: Windows Server 2022 or 2025, or Linux with systemd; a
  multicore 64-bit processor, 8 GB of memory, 500 GB of storage. Browsers and tablets: a current Chromium-based browser
  (Chrome, Edge), 8 GB of memory.
* The job server and its workers run on any such computer, workers reaching the server over the network; HTTPS comes
  from a reverse proxy ([job-server.md](job-server.md)).
* For mails from jobs or problem reports: a relay command that delivers a MIME message (for example `msmtp`).

To check a new installation, write the demo model and open it as the configurator's model:

```
seized-schematic-cli admin demo-model demo.sscm
```

The model holds the tutorial's feeder libraries and project `Demo` with one feeder.

## Install, update and remove

Every package holds the desktop program, the command-line tool, the server, a sample startup file, the compatibility
table and the licences. Check a download against the release's `SHA256SUMS`.

| System | Package | Install | Remove |
|---|---|---|---|
| Windows | `…-windows-x86_64-setup.exe` | run it | *Settings > Apps*, or the start menu's entry |
| macOS | `…-macos-aarch64.dmg` | drag the program to *Applications* | move it to the bin |
| Debian, Ubuntu | `…_amd64.deb` | `sudo apt install ./FILE` | `sudo apt remove seized-schematic` |
| Fedora, openSUSE | `….x86_64.rpm` | `sudo dnf install ./FILE` | `sudo dnf remove seized-schematic` |
| Any Linux | `…-linux-x86_64.tar.gz` | unpack, run from the folder | delete the folder |

Removing the program leaves projects, settings and the server's data. On Linux a startup or defaults file you put
into `/opt/seized-schematic` stays there too. A newer package of the same series (major.minor)
replaces the installed one. Another series installs beside it with the Windows setup and the Linux archive.

Remove services (below) before the program they run.

### Windows: variants and options

The setup asks for the language, the variant (stand-alone or shared), the folder, and whether to add start menu entries,
a desktop icon, the file association of `.ssch` and the demo model. It installs for the current user, without
administrator rights; `/ALLUSERS` installs for everyone. The *shared* variant brings a startup file that keeps every
user's settings and projects in the user's own folders.

Unattended, for a rollout:

```
seized-schematic-1.2.3-windows-x86_64-setup.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /ALLUSERS /LOADINF=answers.inf
```

| Parameter | Effect |
|---|---|
| `/SILENT`, `/VERYSILENT` | no wizard; without and with hiding the progress |
| `/SUPPRESSMSGBOXES`, `/NORESTART` | no questions, no restart |
| `/ALLUSERS`, `/CURRENTUSER` | for the computer (administrator) or the user |
| `/LANG=de` or `en` | the setup's language, and the program's unless `/PROGRAMLANG` is given |
| `/DIR=PATH` | the folder |
| `/TYPE=standalone` or `shared` | the variant |
| `/TASKS=startmenu,desktopicon,associate,demo` | exactly these extras; `/TASKS=` for none |
| `/SAVEINF=FILE`, `/LOADINF=FILE` | write the answers of this installation, or repeat them |
| `/LOG=FILE` | the log; without it, a log in the temporary folder |
| `/SETTINGS=FILE` | a settings file of a configuration folder (`user/NAME.toml`) whose values, the language apart, become every user's defaults |
| `/PROGRAMLANG=de` or `en` | the program's default language |
| `/PROJECTS=PATH`, `/TEMPLATES=PATH` | the default folders for projects and project templates |

The exit code is 0 when everything was installed. Remove it unattended with `unins000.exe /VERYSILENT` in its folder.

### Defaults for all users

`seized-schematic.defaults.toml` beside the programs holds the values users start from, and return to when they reset a
setting. The setup's last four parameters write it; so does, on every system and at any time:

```
seized-schematic-cli admin defaults --import settings.toml --language de --set user.projects_dir=D:\Projects
seized-schematic-cli admin defaults --clear
```

### Updates

The program looks for a new version at start when the company setting *Management > Check for a new version* is on; it is
off in a new installation. The request goes to *Address of the release list* and says the program's version, nothing
about the user. A newer version is a message and a symbol in the status bar. *Help > Updates and add-ons* reads the list
at any time, downloads versions, tools and add-ons, checks them and opens the system's installer.

A company without internet access serves its own copy: put a release's packages and `releases.json` in a folder, then
either any HTTPS web server, or

```
seized-server downloads --data DIR --from FOLDER
```

which offers them to the server's signed-in users at `/downloads`; the setting is then
`https://SERVER/api/v1/downloads/releases.json`, and the program uses its connection to that server.

## The parts catalog

The operator of a server fills the parts catalog portal that all its organizations see (ADR-0151):

```
seized-server catalog --data DIR --package FILE [--extras FILE]
seized-server catalog --data DIR --selectors FILE
seized-server catalog --data DIR --manufacturer NAME --contact ADDRESS
seized-server catalog --data DIR --messages
seized-server catalog --data DIR --request ID --status TEXT
```

* **`--package`** is a parts package as the program exports it. A part loaded again is replaced. `--extras` is a JSON
  list that adds files and flags to a part:

  ```json
  [{"number": "ACME.V1", "variant": "1", "macro_file": "v1.sschwm", "dxf_file": "v1.dxf",
    "graphics": ["v1.sschwm", "v1.sschlm"], "catalog": "Valves 2026",
    "classes": ["ECLASS 27-37-10-03"], "conformant": true, "data_sheet": "https://acme.example/v1"}]
  ```

  `graphics` names window, symbol and 3D macros to show in the browser. The command line program beside the server
  draws them (`--program FILE` names another one).
* **`--selectors`** replaces the manufacturers' selection aids and configurators:

  ```json
  [{"id": "valves", "manufacturer": "ACME", "name": "Find a valve",
    "way": {"Guide": [{"name": "Pressure", "property": "part.type_number"}]}},
   {"id": "builder", "manufacturer": "ACME", "name": "Valve builder",
    "way": {"Configurator": "https://acme.example/build?part={part}&back={return}"}}]
  ```

  A guide narrows the manufacturer's parts by the values of these properties. A configurator is a page of the
  manufacturer's. It gets the part's number and the address to go back to, and appends the numbers of the parts it
  found, percent-encoded and separated by `;`.
* **`--contact`** is the address that gets the feedback on a manufacturer's parts and the requests for them, by mail and
  with the sender's name, address and organization. An empty one stops that.
* **`--messages`** prints feedback and requests, one line of JSON each. **`--status`** says what became of a request; its
  organization sees it. `In progress`, `Delivered` and `Declined` are shown in the reader's language.

## The server as a service

```
seized-server init --data /var/lib/seized --org "My company" --admin admin@example.com
sudo seized-server service install --data /var/lib/seized --addr 127.0.0.1:8650
sudo seized-server service uninstall
```

This works alike with systemd, launchd and the Windows service manager (there in an administrator's terminal). Every
option of `serve` may follow. On Linux and macOS the service runs as the owner of the data folder, or as `--user`; on
Windows as an account of its own, with rights to the data folder only, so the program must be installed with `/ALLUSERS`
for it to be readable.

**Upgrade:** `service uninstall`, copy the whole data folder to a safe place, install the new package, then the same
`service install` again: it starts the new version on the same data. The new version converts `server.db` at its first
start and an older version cannot read it afterwards, so the copy is the only way back. Copy while the server is
stopped, because the newest changes may still be in files beside `server.db`. A name that is in use is refused. **Several versions** run side by side with `--name`, a data folder and an
address of their own.

### Accounts and sign-in

People sign in at `https://SERVER/account/`. The server needs to know the address they reach it at, and how to send mails:

```
sudo seized-server service install --data /var/lib/seized --addr 127.0.0.1:8650 \
  --url https://cloud.example.com --mail-relay "msmtp -t" --mail-from cloud@example.com --contact it@example.com
```

| Option | Effect |
|---|---|
| `--url` | the address in mails and links, and the way back from sign-in providers. With `https://`, browsers send the sign-in over HTTPS only. |
| `--mail-relay`, `--mail-from` | a command that gets each mail as a MIME message on its input, and the sender. Without it, `seized-server mails` sends them when you run it. |
| `--registration` | `invited` (the default) or `open`: anybody may register and make free organizations of their own |
| `--proxy` | the network address of a reverse proxy on another computer; may be given more than once |
| `--free-storage` | the megabytes a free organization may store, 1024 by default |
| `--assistant` | the address of an AI service that organizations may use for the assistant, for example `https://api.anthropic.com`; may be given more than once |
| `--program` | the command line program `seized-schematic-cli`, which draws projects that are published from the browser and generates projects there; without the option the one beside the server, with `none` no such program: projects are then published and generated in the desktop program only |
| `--contact` | whom members write to, to rename or delete a company organization |

Phones let a page use the camera over HTTPS only: without it, the codes of the machine documentation are read from
pictures.

The reverse proxy must offer HTTPS, pass requests on unchanged and add the client's address to `X-Forwarded-For`. The
server limits wrong passwords, codes and mails for each client, and believes this header only from a proxy on the same
computer or one named with `--proxy`. Behind a proxy on another computer that is not named, everybody counts as one
client, and one of them can make the others wait. Behind one on the same computer that does not add the header, there
are no limits for each client.

`server.db` holds the client secrets of sign-in providers and, for up to an hour, the directory permission of an
administrator who connects one. The server makes it readable for its own user only. Treat copies of it as secrets too.

The administrator named at `init` registers with that address and is the organization's main administrator. A further
company organization is made for a customer number of your choice. The command shows a serial number once; the first
person who registers with both is its main administrator and invites the others.

```
seized-server company --data DIR --org "Plant" --customer 4711
seized-server company --data DIR --org "Plant" --rename "Works"
seized-server company --data DIR --org "Works" --main-administrator ann@example.com
seized-server company --data DIR --org "Works" --disconnect-directory
seized-server company --data DIR --org "Works" --delete
```

`--main-administrator` hands the organization to another member, for example when the main administrator has left.
`--disconnect-directory` lets the members sign in again when the organization's directory cannot be reached any more.

**After an upgrade from a version without sign-ins,** everybody's access token goes on working. When a member registers
with their address, or accepts an invitation, the tokens made for them until then end, the one from `init` included:
somebody else may know them. They create new ones in their account. Give programs such as workers a member of their own.

**Other providers' accounts.** Register the server as a web application at the provider, with the way back
`https://SERVER/api/v1/identity/external/callback`, put the client secret into a file, and:

```
seized-server provider --data DIR --key work --kind entra --name Microsoft --client ID --secret-file FILE
seized-server provider --data DIR --key google --kind google --name Google --client ID --secret-file FILE
seized-server provider --data DIR --key own --kind openid --name "Our sign-in" --issuer https://id.example.com \
  --client ID --secret-file FILE
```

* Microsoft Entra ID: an app registration for accounts in any organizational directory, with the delegated permissions
  `openid`, `profile`, `email`, `User.ReadBasic.All` and `GroupMember.Read.All`. For one tenant only, give
  `--issuer https://login.microsoftonline.com/TENANT-ID/v2.0`. Who may sign in is set in the tenant's enterprise application.
  Add the optional claim `auth_time` to the ID token (*Token configuration*). Without it people sign in, but cannot
  confirm with Microsoft what needs a fresh sign-in, such as creating a token.
* Google: an OAuth client of the type web application. Only Google Workspace accounts are taken.

A running server knows a new provider at once.

### Offer the assistant

Without `--assistant` there is no assistant. With it, an administrator of a company organization opens
`https://SERVER/assistant/`, chooses one of the services you named under **Settings…**, and enters a model and the
organization's key. The service bills the organization. It must offer the Messages API (`/v1/messages`), and its address
must begin with `https://`, except on the same computer.

The service gets the members' messages and what the assistant reads for them, with their rights. `server.db` holds the
keys and the chats: keep it and copies of it secret (ADR-0323).

### Watch the server and read usage reports

`GET /api/v1/health` answers `{"status": "ok"}` while the server and its database work; it needs no sign-in.

People who take part in the improvement program send a report of counts when their program ends (ADR-0322).
`seized-server usage --data DIR` prints the last 50,000, a line of JSON each. The server keeps no name and no address
with them, and they cannot be read over the network.

## The library synchronizer as a service

A harness library whose master data are in another parts database is kept in step by a synchronizer (ADR-0286). List the
libraries in the application first (**Synchronizer…** in the menu of the harness library, tab **Settings**), then:

```
sudo seized-server synchronizer install --config /home/ann/.config/seized
sudo seized-server synchronizer uninstall --config /home/ann/.config/seized
```

`--config` is the configuration folder of the user who listed them. The service reads and writes the listed databases, so
its account (the folder's owner, or `--user`) needs rights to them; SQL Server is reached with Windows authentication
only. `synchronizer run --config …` does the same in a terminal.

## Variants

The packages install one program for one of two base variants; everything else is the same programs started with
other options. The Windows setup offers both; on the other systems the startup file below makes an installation shared.

| Variant | What runs where |
|---|---|
| Stand-alone | Program, configuration folder, workspace and model files on one computer. Models move between users as files. |
| Shared | Program and models on a file share; each client starts the program from the share with its own startup file naming a local configuration folder and workspace. Several users edit one model at once. |
| Job server | `seized-schematic-cli job-server` (with `--autostart` a worker in the same process), or `seized-server` behind a reverse proxy, with workers on other computers (`seized-schematic-cli worker`). |
| Worker | `seized-schematic-cli worker` on any computer that reaches the job server. |
| Service | `seized-server service install` (above), or the joint process as a systemd unit ([job-server.md](job-server.md)): a system service that answers REST requests with generated documents. |

The reference's web variant, with the configurator in a browser, has no counterpart.

```mermaid
flowchart LR
  subgraph Client1[Client 1]
    S1[startup file] --> P1[seized-schematic]
    P1 --> C1[(configuration)]
    P1 --> W1[(workspace)]
  end
  subgraph Client2[Client 2]
    S2[startup file] --> P2[seized-schematic]
    P2 --> C2[(configuration)]
    P2 --> W2[(workspace)]
  end
  subgraph Share[File share]
    I[installation: program, resources]
    M[(model files)]
  end
  P1 -. runs from .-> I
  P2 -. runs from .-> I
  P1 --> M
  P2 --> M
```

```mermaid
flowchart LR
  R[REST client or browser] --> X[reverse proxy, HTTPS] --> J[seized-server: queue]
  J <--> W1[worker 1: seized-schematic-cli worker]
  J <--> W2[worker 2]
  W1 --> D[(job definitions, models)]
  W2 --> D
```

Symbols: a box with a program name is an executable, a cylinder a folder or file the process writes, a dashed arrow
a process started from a folder it only reads.

## Feature modules

Besides the core configurator (libraries, components, formulas, forms, projects, editors), six modules are switched
for the whole installation in the company settings, page **Features**:

| Module | Setting | New installation |
|---|---|---|
| Text generation | `company.features.text_generation` | on |
| Form UI editor | `company.features.form_editor` | on |
| Job server | `company.features.job_server` | off |
| Schematic generation | `company.features.schematic_generation` | on |
| 3D layout generation | `company.features.layout3d_generation` | on |
| Scripting | `company.features.scripting` | on |

A module that is off has no commands on the ribbon, in the menus or on the keys, and no pages in the editors; the
desktop's job server worker does not start. Scripts, the command line and job definitions still run its commands.
Switching the job server on gives the Job server group (open the administration page, start and stop the desktop's
worker).

Who uses which of the program's larger modules, such as 3D panel layout or wire harness design, can be limited with a
module policy or an optional seat server: [seat-server.md](seat-server.md).

## Folder layout

| Folder | Rights | Content |
|---|---|---|
| Installation | read | the programs, `seized-schematic.ini` (the startup file), `seized-schematic.defaults.toml` (defaults for all users), shipped resources |
| Configuration folder (`-configuration`, else the system's) | read and write, local per client | `company/`, `station/`, `user/<name>.toml` settings, the rights database, `dropins/` plug-ins, the system messages |
| Workspace (`-data`) | read and write, private per user | projects, templates, symbols, macros, forms, plot frames, master data: everything that defaults below the user's documents |
| Resources (global resource path) | read and write | discipline content: macros, notes, images, exported files |
| Temporary folder | read and write | the system's own, for interim files |

With `-configuration` and `-data` set, a start writes into those two folders only (and the system's temporary
folder), so a user who may write nowhere else can run it.

## Shared installation

1. Install to the share (`/TYPE=shared`), or copy the installation there; users need only read access to it. Put the model files in a folder all
   model developers may write.
2. For each client, write a startup file beside a link to the program on the share (or name it with
   `-startup FILE`). It must set the local configuration folder and workspace **before the first start**:

   ```
   -configuration
   %LOCALAPPDATA%/Seized Schematic/configuration
   -data
   %USERPROFILE%/Seized Schematic
   -vmargs
   -Dconfigurator.connection=//server/models/plant.sscm;mode=read-write
   ```

3. Start the program from the link. Each client keeps its settings, caches and documents in its own folders.

Two clients edit one model at the same time: each save writes that client's own changes, so neither loses the
other's saved work. When both changed the same object, the later save wins without a warning.

## Back up, update and reinstall

All three use the configuration archive: the whole configuration folder (every user's settings, the station's and
company's, the rights database, the drop-ins) as one file.

```
seized-schematic-cli admin backup <configuration folder> configuration.zip
seized-schematic-cli admin restore configuration.zip <configuration folder> [--replace]
```

**Back up regularly.** With `--resources` the same commands save a resource folder. With `--since` an archive holds only
what changed after an earlier one:

```
seized-schematic-cli admin backup <folder> full.zip --resources
seized-schematic-cli admin backup <folder> monday.zip --resources --since full.zip
seized-schematic-cli admin backup <folder> tuesday.zip --resources --since full.zip
seized-schematic-cli admin restore full.zip tuesday.zip <folder> --resources --replace
```

* *Differential*, as above: every archive builds on the full one. A restore needs the full one and the latest.
* *Incremental*: every archive builds on the one before (`--since monday.zip` on Tuesday). The archives are smaller, and
  a restore needs all of them, in order.

Restoring checks that nothing is missing before it writes, and files deleted meanwhile stay deleted. The model is one
file: copy it while nobody saves, or export it (`config.export_model`), and give the files names with their date. Both
can be a scheduled script. A model file of an older version is upgraded when it is opened writable; open it once before
importing from it or serving it read-only.

**Update to a new version (stand-alone):**

1. Back up the configuration folder (`admin backup`), the startup file and the resources folder.
2. Replace the installation folder with the new version.
3. Restore the configuration (`admin restore`), copy the startup file back and apply its changes, copy the resources.
4. Start: the users' settings are back; a first start of a new version asks which settings layers to keep and
   brings the shipped master data.
5. For schematic generation, regenerate macros and templates made with an older version and synchronize the
   discipline components; for the job server, install the new server and workers and adapt their options (a service:
   uninstall it before and install it again after).

**Reinstall a shared installation:** as above, for the share's configuration folder and every client's startup
file; every user's settings are in the one archive.

**Repair a shared configuration folder** that a client started without its own `-configuration` changed:

1. Quit every client.
2. Correct the client's startup file (`-configuration`, `-data`).
3. Restore the archive over the shared folder: `admin restore configuration.zip <folder> --replace`. The folder holds
   exactly the archive again; what the faulty start added is gone.

Keep an archive of a fresh shared configuration (for example in `install/configuration.zip` on the share) for this.
