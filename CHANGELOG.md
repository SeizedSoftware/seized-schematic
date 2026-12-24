# Changelog

What changed for users, newest first, as plain text: the release list and the download manager show a version's section
as it is written ([docs/release.md](docs/release.md)). Versions follow [Semantic Versioning](https://semver.org):
releases of one series (major.minor) replace each other, series install side by side.

## 0.1.0 (unreleased)

The first release with packages.

* Setup for Windows, disk image for macOS (Apple silicon), Debian, RPM and archive packages for Linux, each with the
  desktop program, the command-line tool and the server.
* Unattended installation, with default settings every user starts from.
* The command "seized-server service install" runs the server as a service on every system.
* Optional check for new versions, and "Updates and add-ons" to download versions, tools and add-ons.
* Remote access: other programs can run actions in an open program, over HTTP or with a client library. Off by default.
* Agents get their answers while the window is minimized.
* The parameter "/Frame:0" hides the window.
* Server: people register and sign in with a password, two factors, or an account at Microsoft, Google or another
  OpenID Connect provider, belong to several organizations and have a role in each product.
* Server: pages for the account, the users and their roles, in English and German; the viewer, the downloads and the
  jobs use the same sign-in.
* Server, important for existing servers: a Designer of the parts library could read or remove any file the server can
  reach. That is closed. Databases with views or triggers are refused, and guests no longer start or stop jobs.
* Sign in to the server from the program, through the browser or with a password; the ribbon shows the services of your
  roles, and a dashboard shows what is new.
* "Network settings" for proxies, with a connection test; certificates are those of the operating system.
* Assistant: chats with an AI service your organization chooses, with its own key, in the browser and in the program. It
  reads what you may read on the server and changes the open project in steps you can undo. Off until it is set up.
* Improvement program: only after a yes, and only to your company's own server.
* Server: before upgrading an existing server, stop it and copy its whole data folder. The new version converts the
  database at its first start and an older version cannot read it afterwards.
* Server: tokens made for a member end when that member registers. Workers need the role "Worker", and with several
  organizations "--results" names the organization of each folder ("--results NAME=FOLDER").
* Project generator: libraries are written in the window (variables, rules, elements, formulas), and answers go to and come
  from spreadsheet and XML files.
* Production guidance: wires, part models, drill holes and schematic pages, labels, wire machines, comments by mail, and a
  package for other applications.
* Project backups and copies contain the 3D models. Earlier test builds left them out: back up such projects again.
* Configurator: forms show web pages. A panel shows the job server's workers, jobs and logs; jobs can be cancelled and
  carry a note.
* Configurator: "Problem report…" packs a description and what support needs into an archive.
* Job server: HTTPS with the certificate of a key store ("--https-addr", "--key-store").
* The compatibility table of operating systems and partner systems ships with the program.
* Optional: a seat server gives out bundles of modules in a company, with rights, borrowing, a standby server and usage
  reports ("seized-server seats"). Without one nothing changes: there are no licences and every module is available.
