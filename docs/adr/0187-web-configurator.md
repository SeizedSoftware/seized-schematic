# ADR-0187: The web configurator and backups

**Status:** accepted (2026-12-02) · **Spec:** ECA-005 to ECA-009, ECA-059, ECA-064, ECA-066 to ECA-068, ECU-002 (renderer
choice) (T11.62) · **Builds on:** ADR-0177 (form UI), ADR-0182 (startup file), ADR-0199 (job server), ADR-0200
(configuration archive)

## Context

The reference offers a browser configurator: a model server holding one model per browser session copied from a
base model, a servlet web server rendering the form UIs, and a web archive whose descriptor names the model, the
project component with the initial form, the form, the model server and an idle timeout. Download links carry an
alias host. HTTPS is set up in the servlet container. The desktop's form editor can render pages with a second
engine (the browser's) instead of its own.

Here the form UI is rendered by egui (`config_form_ui`), formulas and configurator commands run in the desktop's
`AppState`, which the command-line engine wraps. `seized-server` is a separate crate below the application: it
cannot reach the engine.

## Decision

* **One HTML renderer, one request handler, two hosts** (`seized_schematic::web_config`). The renderer turns a
  form page of a project component into HTML: groups, lines, tabbed panes (every tab as a section), gaps, labels,
  text, check and combo inputs, action buttons and loops; other elements show a note that the browser does not
  offer them. A small hand-written script submits a changed input, as the web viewer's does (ADR-0147). A post
  writes the inputs through the unit of work (the same parameter writer as the desktop) and runs a pressed action
  by its position in the page, then the page is drawn again. Hosts:
  * **The web configurator** (`seized-schematic-cli web`, or the program itself when its startup file names a
    server port): every browser session gets a cookie and its own copy `<session folder>/<session>.sscm` of
    `<base folder>/<model>.sscm`, opened in an engine of its own, showing the initial form of the configured
    component. Files the session's commands write into its project output folder are listed as download links
    whose scheme and host are the download alias. Idle sessions end after the configured seconds and their files
    are removed.
  * **The desktop's second renderer** (ECU-002): with `user.configurator.form_renderer = html`, opening a form page
    starts a listener on `127.0.0.1` (a random port, a random token in every URL) and opens the page in the system
    browser, without asking. The window's frame loop answers its requests against the desktop's own model, so edits
    in the browser are edits of the open model.
* **Not in `seized-server`.** The plan sketched the web configurator there; it needs formulas, the form UI and the
  configurator commands, which live in the application. The web configurator is the application's engine in server
  mode, beside the job server's worker (ADR-0199), which made the same choice.
* **Startup options of the server variant** (ECA-006, ECA-059): `-Dconfigurator.server_port`,
  `-Dconfigurator.base_models`, `-Dconfigurator.session_models`, `-Dconfigurator.download_alias`, and the
  descriptor's values `-Dconfigurator.web_model`, `-Dconfigurator.web_component`, `-Dconfigurator.web_form`,
  `-Dconfigurator.idle_seconds`. With a port, the program starts as the web configurator instead of a window: a
  stand-alone install is converted by three lines in its startup file. Paths take `%NAME%` like every option.
* **No servlet container, no web archive.** The call URL is `http://<host>:<port>/<app>/main`, `<app>` given by
  `-Dconfigurator.web_app` (default `web`). Upgrading is replacing the binary and restarting the service; HTTPS is
  the reverse proxy's (ADR-0146), with the sample proxy configuration in `docs/web-configurator.md`.
* **HTTP is answered by the standard library**, one request at a time on one thread: the engine is single-threaded,
  sessions are few, and the handler is tested without sockets (the CI runner forbids loopback connections).
* **Backups** (ECA-066 to ECA-068): resource folders are archived like the configuration folder (ADR-0200), one
  generic folder archive with a manifest naming the kind and the source folder; restore puts the tree back with its
  full path, below a chosen folder (relative path) or flat (no path), optionally clearing the target first.
  Preferences go out and back in through the settings exchange file (API-026), the model through the model exchange
  file (ECU-066).

## Alternatives considered

* **Rendering the egui page in the browser (WebAssembly).** One renderer for both, but a second build target, a
  model and command protocol to the server, and pages that are not documents (no links, no browser forms).
* **Async HTTP with a worker pool.** Every request needs the session's engine, which is not `Send`; a pool would
  serialize on it anyway.

## Consequences

* `web_config` is the single place a form page becomes HTML; the desktop and the server variant cannot drift.
* The browser offers a subset of the elements (KNOWN-GAPS lists the rest).
* A web session is a model file on disk; ending it removes the file.
