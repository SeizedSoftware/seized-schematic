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
* Project generator: libraries are written in the window (variables, rules, elements, formulas), and answers go to and come
  from spreadsheet and XML files.
* Production guidance: wires, part models, drill holes and schematic pages, labels, wire machines, comments by mail, and a
  package for other applications.
* Project backups and copies contain the 3D models. Earlier test builds left them out: back up such projects again.
* The compatibility table of operating systems and partner systems ships with the program.
