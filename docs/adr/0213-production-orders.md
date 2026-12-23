# ADR-0213: Production guidance: the order service

**Status:** accepted (2026-12-02) · **Spec:** BLD-028, BLD-029 (T12.11); BLD-030…051 build on it · **Builds on:**
ADR-0146 (the self-hostable server), ADR-0148 (backups read with the desktop's code)

## Context

Production guidance takes what engineering produced into the workshop: an administrator creates orders from a project
(or, without a project, from a spreadsheet), workers open an order at their workplace and step through mounting rails
and ducts, placing components and wiring connections, and a checker confirms the wiring. Several people work at once,
so an order lives on a server, not in the project file, and must know who has it open.

## Decision

* **The order model is plain data in `seized_core::prod_order`.** An order's data holds its rails and ducts (designation,
  kind, length, enclosure), components (device tag, part number, enclosure and mounting site) and connections
  (designation, source and target, colour, cross-section), each with a work state (open, done, and for connections
  checked or faulty) and any extra columns a spreadsheet brought. It is built from a project's document with the project's
  own device-tag settings, or from the rows of the spreadsheet template: a fixed header (`Kind, Designation, Part number,
  Description, Enclosure, Mounting site, From, To, Length, Colour, Cross-section`) whose order must be kept, further
  columns becoming extra fields.
* **Statuses are derived, not stored**: in check mode; checked, with or without errors (every connection checked);
  mounted but unchecked (everything done); created (nothing done); idle (last edited two or more days ago); in
  progress otherwise.
* **The order service lives in `seized-server`** (`/api/v1/orders`) beside data management, in the same database (each
  order one JSON row): an
  order is created from order data the desktop built, from a project backup in data management (restored and read with
  the desktop's code), or from spreadsheet rows; a series creates up to 30 orders from one source, refusing more.
  Opening an order marks it in use by the caller until closed; bulk actions (rename, assign workplace, delete) are
  refused while any chosen order is in use. Managing orders needs the data-management Designer role or higher; opening
  one any signed-in role.
* **Series are created in one request.** The spec's background creation is a server detail; at 30 orders the request
  stays short.

* **Updates carry the work over (T12.12).** Items are matched by identity (rails and ducts by designation, components
  by device tag, connections by their two ends either way round); their work state stays, a new item is open. Done
  items that are gone or moved become modifications in modification mode, worked off in the Modifications step, which
  excludes the other three steps and they it. Updates are refused in check mode. Links follow BLD-031's query order;
  the desktop opens one on the connected server, checking login, workplace and enclosure before opening the order.
* **The production client is an application mode (T12.13)** covering the window, like the backstage view: header,
  menu, dashboard of work steps and the work list. Its administration opens with the organization's access code
  (initially 0000, at least four characters), which the server stores hashed and checks on every administrative request
  together with the Designer role, so a user who learns the code still cannot manage orders. Settings (working
  directory, clean-up with at least one finite limit, mail server, help URL) live per organization on the server; the
  mail password is never sent back.
* **Work on an open order is one endpoint (T12.14).** `POST /orders/{id}/work` takes a tagged action (set states, a
  status click with the list's filter, a rail node, a lock) for whoever has the order open; the answer is the order and
  the item to open next, so client and server agree on what "next" is. Locks are per item and keep others' changes out;
  a rail node's state goes to the rail and everything mounted on it.
* **Connections (T12.15)** are installed by ends or whole through the same work endpoint; the order computes the
  state (one end partially installed, both installed). A daisy chain's colours are derived from the shared connection
  points, never stored. Property edits of spreadsheet orders follow the order's edit rules (on or off, value ranges,
  locked properties), set only while nobody works on the order, and each change goes to the order's history.
* **Instructions, comments and tags live in the order (T12.16).** Instructions come from the template and record who
  read and who confirmed them; comments carry their files in the order (at most 8 MB each) and are mailed through the
  server's outbox, which now holds attachments, so the operator's relay sends them; tags are the organization's (at
  most five, in the production settings) and are put on items by key.
* **Check mode and monitoring derive from the order (T12.17).** Entering check mode turns installed connections into
  "to be checked" and locks all other work; each check click cycles checked, correction required, to be checked. Every
  state-changing work action is stamped (who, when, step, items) in the order's activity, which gives the processing
  time (gaps of 5 s to 10 minutes, the last change the end) and the monitoring's counts; nothing is stored twice.
* **The production 3D view draws boxes (T12.18).** An order built from a project carries its mounting layout as
  world-space boxes, each linked to its work list row, so the workshop needs neither the project nor its models; the
  view colours them by transparency level, highlights and focuses the selected row's box and clips along Z.
* **Devices stay on the workshop's side (T12.19).** The scanner types into the scan field and is matched by the client;
  label data is text the printer vendor's software lays out; workplaces and their PINs live in the organization's
  production settings, checked on the server at sign-in (the PIN never goes back to a client); the wire-fabrication
  machine's CSV is read into the order as each wire's holder. Nothing is sent to a device's address yet.
* **Schemes are the organization's, choices the user's (T12.20).** Workflow switches and column, property and button
  schemes live in the production settings, checked as a whole when stored and read by every user through
  `GET /production/workflow`; which scheme a user shows and their display settings stay on the workshop computer
  (`production-user.json`), so a shared workstation keeps its look without a server round trip.
* **The API**: `GET /orders` (the overview), `POST /orders` (`{name, source, workplaces}`, the source
  `{"from": "data" | "item" | "rows", ...}`), `POST /orders/series` (`{base, count, source, names, workplaces}`),
  `GET /orders/{id}`, `POST /orders/{id}/open`, `POST /orders/{id}/close`, `POST /orders/{id}/update` (`{source}`),
  `POST /orders/{id}/settings` (`{check_mode, modification_mode}`), `POST /orders/{id}/steps` (`{step}`),
  `POST /orders/{id}/steps/leave`, `POST /orders/{id}/work` (`{action: "set" | "click" | "rail_node" | "lock" | "end" | "whole" | "edit", ...}`),
  `POST /orders/{id}/instructions` (`{rows}`), `POST /orders/{id}/instructions/delete`, `POST /orders/{id}/tags`
  (`{items, tag, on}`), `POST /orders/{id}/comments/mail` (`{indexes, to}`), `GET /orders/{id}/report` (CSV), `GET /monitoring?from&to`,
  `POST /orders/bulk` (`{ids, action: "rename" | "assign_workplace" | "delete", ...}`), `POST /orders/{id}/holders`
  (`{csv}`), for the administration `POST /production/unlock`, `POST /production/settings/read`,
  `PUT /production/settings` and `POST /production/cleanup` (each with `{code, request}`), and for every user
  `GET /production/help`, `GET /production/workflow` (switches and schemes) and `POST /production/sign_in`
  (`{id, pin}`); `seized_cloud::Client` has a method for each.

## Alternatives considered

* **Orders inside the project file.** Workers would contend for the project's lock and the order would follow the
  project's undo history, which production does not want.

## Consequences

* Updates from a newer project, modification mode and deep links (T12.12), the production client (T12.13) and the work
  steps (T12.14…T12.19) work on this model and service.
