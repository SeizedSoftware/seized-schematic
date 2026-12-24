# Agents and the MCP server

Seized Schematic answers the Model Context Protocol (MCP) itself, so an AI agent (a coding assistant, a chat
application, a pipeline) works on the project you have open, live. Decision: [ADR-0194](adr/0194-mcp-server.md);
requirements: [s5-agent-mcp.md](spec/s5-agent-mcp.md); plan: [phase-13.md](plan/phase-13.md). Programs that only run
actions use [remote control](remote.md), with the same tokens.

## Switching it on

Settings, page **AI agents (MCP)**:

* **Run the MCP server**: off by default.
* **Port**: 0 takes a free port; the status bar shows the address, `MCP http://127.0.0.1:<port>/mcp`, and the names of
  the connected clients.
* **Interface**: `127.0.0.1`, so only programs on this computer reach it. Another address lets other computers connect,
  which the page warns about.
* **Tokens**: one per client. Type its name and press **Create token**; the token is shown once below the page and kept
  in your user settings as a hash (`name sha256:… profile`), so nobody can read it there. Delete its line to revoke it.
* **Profile of stdio clients** and **Ask before deleting more than**: see below.

## What an agent may do

Every client has a profile ([ADR-0197](adr/0197-agent-permissions-and-audit.md)), the third word of its token line:

| Profile | May |
|---|---|
| `read` | read the project |
| `edit` (the default) | also change the open project |
| `files` | also write files inside the project folder |
| `external` | also act outside the project: other files, mail, programs, network |

Every tool needs a profile; a call beyond the client's profile is refused with a tool error, and nothing changes. An
agent cannot change profiles, tokens or these settings.

Some calls wait for you: deleting more objects at once than the limit in the settings, replacing files, writing into a
folder that holds some, and leaving the open project. The window asks which agent wants to do what, **Allow** runs it,
**Refuse** answers the agent with an error and changes nothing. A headless instance (`--mcp` without a running window)
asks through its client when that supports MCP elicitation, and refuses such calls when it does not.

Click the MCP entry in the status bar for the **connected agents**: client, program, profile, the last call and its page.
**Follow** opens the pages an agent works on, **End session** disconnects it.

**Stop agents** in the status bar (or the command `mcp.stop_all`) ends every agent session and refuses every call
waiting for you; the clients must connect again.

## The audit log

Every call is written to `agent-audit.jsonl` in the project's folder (in the configuration folder when no project is
open): when, which client, which tool with which arguments, the outcome (`ok`, `error`, `refused`, `permission`), its
message, how long it took, its session and the undo step it made. `mcp.export_audit File=…` writes it as CSV.

## Connecting a client

Over HTTP (Streamable HTTP), with the token as a bearer token:

```json
{
  "mcpServers": {
    "seized-schematic": {
      "type": "http",
      "url": "http://127.0.0.1:<port>/mcp",
      "headers": { "Authorization": "Bearer <token>" }
    }
  }
}
```

Over stdio, through the program:

```json
{
  "mcpServers": {
    "seized-schematic": { "command": "seized-schematic", "args": ["--mcp", "<project.ssch>"] }
  }
}
```

With `--mcp` the program attaches to your running instance when its server is on (it finds it through a file in
your local data folder), so the agent works on what you see; otherwise it opens the project headless and answers
itself. `--mcp --headless <project.ssch>` always runs headless, for pipelines and scripted agents: every change is
written to the project as it is made, checks and rendering work without a window, and calls that would ask a person
are refused ([ADR-0208](adr/0208-several-agents-and-headless-use.md)).

Several agents can work at once, each with its own token: their steps carry their names in the undo history, each
has its own profile, checkpoints and subscriptions, and undo through `history.undo` only reaches its own steps. Their
calls are answered one at a time, in the order they arrive; a call that comes while a batch runs waits for it.

## What it offers

Every action scripts may call is also a tool, named by its id ([ADR-0195](adr/0195-agent-tool-surface.md)): its
parameters are the tool's arguments, typed, and the answer is the calling context after the call, with
`waits_for_user` when the action opened a dialog. Actions that only show something at the window, and everything touching
settings, rights or this server, are not offered ([ADR-0298](adr/0298-agents-server.md)). Many actions work on the
selection: `objects.select` sets it. The resource
`seized://tools` lists every tool with its schema, the profile it needs and the requirements it serves. An action a
script or plug-in adds is a tool at the client's next listing.

The curated tools:

| Kind | Name | What |
|---|---|---|
| Tool | `project.tree` (read) | The open project's name and its pages, each with its id |
| Tool | `objects.select` (read) | Selects objects of a page, or pages, for the actions that work on the selection |
| Tool | `object.set_property` (edit) | Sets a property of an object, parsed as the property grid parses it; `unit` names the unit apart |
| Tool | `objects.delete` (edit) | Deletes elements of one page as Delete in the editor does; many at once ask first |
| Tool | `page.add_text` (edit) | Places a text on a page, or from another object |
| Tool | `page.create` (edit) | Creates a page of a type in a function and location structure |
| Tool | `page.set_name` (edit) | Renames a page |
| Tool | `page.move`, `macro.insert_pages` (edit) | Moves pages into another structure; inserts the pages of a page macro |
| Tool | `pages.delete` (edit) | Deletes pages; pages holding many objects ask first |
| Tool | `symbol.place` (edit) | Places a library symbol on a page at millimetres, or from another object, with its device identifier; answers its connection points |
| Tool | `macro.place` (edit) | Places a window or symbol macro, with a value set |
| Tool | `connections.list` (read) | The connections with both ends, colour and cross-section |
| Tool | `connections.update` (edit) | Generates the connections from the drawing again |
| Tool | `connection.create`, `connection.set`, `connection.delete` (edit) | Connects two connection points without a line; sets colour, cross-section, designation, remark; disconnects |
| Tool | `connection.place_symbol` (edit) | Places an angle, T-node, double junction, jumper or break point |
| Tool | `parts.find` (read) | Parts of the parts database by the words in their number, type, description or manufacturer |
| Tool | `device.assign_part` (edit) | Gives a device a part, after its parts or in their place |
| Tool | `cable.create`, `cable.set_part` (edit) | Creates a cable, drawn or unplaced; gives it a part and the part's conductors to its connections |
| Tool | `terminal.create` (edit) | Creates the terminals of a strip, unplaced, from a numbering pattern |
| Tool | `numbering.run` (edit) | Numbers devices, pages, terminals, cables or connections, all or those named |
| Tool | `page.render` (read) | A page or a region of it as a PNG image; devices, texts, graphics or connections boxed and numbered with a key to their ids |
| Tool | `view.render_3d` (read) | A layout space or 3D harness document as a PNG image from a viewpoint, its items numbered |
| Tool | `config.render_form` (read) | A form page of a configurator component as a PNG image, as the form editor shows it |
| Tool | `objects.move` (edit) | Moves elements by millimetres |
| Tool | `view.show` (read) | Opens a page in your editor, zooms to objects or a region and highlights the objects |
| Tool | `checks.run` (read) | Runs the project checks over the project, pages or what changed since a checkpoint; stores nothing |
| Tool | `explain` (read) | Explains a device, a connection, a property or a configurator value |
| Tool | `config.instantiate`, `config.set_value`, `config.enable` (edit) | Builds a configured machine: components, values, on and off |
| Tool | `config.evaluate` (read) | Evaluates a formula on a component, with its trace |
| Tool | `config.validate`, `config.form_ui`, `config.commands` (read) | Checks a formula, form or model with line and column; reads a class's form; lists the commands |
| Tool | `config.set_form_ui`, `config.run_command` (edit) | Writes a class's form; runs a configurator command or sequence action |
| Tool | `config.generate_discipline` (external) | Generates the 3D layout, or text and PLC files, with the message log |
| Tool | `config.generate_schematic` (external) | Generates a configurator project's schematic as a new project and opens it; asks first |
| Tool | `changes.since` (read) | What anyone changed since a position or a checkpoint |
| Tool | `checkpoint.set`, `checkpoint.list`, `checkpoint.delete` (read) | Names the project as it is now, saved with the project; lists, deletes checkpoints |
| Tool | `checkpoint.review` (read) | What the user decided about each step since a checkpoint |
| Tool | `checkpoint.diff` (read) | The steps and the object-level diff since a checkpoint |
| Tool | `checkpoint.revert` (edit) | Takes the project back to a checkpoint as one step; asks when that takes back your own work |
| Tool | `history.undo`, `history.redo` (edit) | Undo or redo, only the agent's own steps |
| Tool | `batch` | Runs several calls in order as one undo step |
| Tool | `objects.query` (read) | Finds objects by class, page, property values and text, a page of results at a time |

## Reading the project

The project is readable as typed data ([ADR-0201](adr/0201-reading-the-model.md)):

| Resource | What |
|---|---|
| `seized://project` | Name, pages, the number of objects of each class, the symbol and harness libraries in use |
| `seized://project/tree` | What `project.tree` answers |
| `seized://page/{id}` | A page and the objects placed on it |
| `seized://project/object/{id}` | Every property of an object, its connection points and its parts |
| `seized://project/parts` | The parts in use with their data, and the devices carrying each |
| `seized://project/configurator` | The open configurator model: projects, components with their values, classes |
| `seized://guidance/symbols/{library}` | The symbols of a library: number, what each is for, connection points |
| `seized://class/{name}` | The property schema of a class: types, units, allowed values, read-only flags |
| `seized://tools` | Every tool with its schema and the profile it needs |

A property comes as its key, label, type, the text the property grid shows, a typed `value` and a read-only flag.
Quantities are `{"value": 0.0025, "unit": "m"}` in the base unit, references `{"ref": "<object id>"}`, geometry `{"shape": …, "unit": "mm"}`.

`objects.query` takes `class`, `page`, `device_tag` (`-Q2` finds `=M1+CAB-Q2`), `where` (a list of `{"key": …, "equals": …}` or `{"key": …, "contains": …}`, or a
comparison of numbers: `greater_than`, `at_least`, `less_than`, `at_most`, with a unit as in `"16 A"`),
`text`, `fields`, `offset` and `limit` (at most 500) and answers `{total, offset, items, next_offset}`; call again with
`next_offset` until it is null. A `part.` key of a function is that of its parts: `{"key": "part.current", "at_least":
"4 A"}` finds the devices whose part is rated for 4 A or more.

## Trying a change first

Every tool that edits only the project takes `"dry_run": true` ([ADR-0202](adr/0202-agent-editing.md)); so does
`batch`. The call runs and is taken back, your selection and recent symbols with it; the answer is what it would have done:

```json
{"dry_run": true, "result": {...}, "diff": {
  "created": [{"id": "...", "class": "text", "parent": "...", "properties": [...]}],
  "deleted": [],
  "changed": [{"id": "...", "class": "page", "properties": [
    {"key": "grid", "slot": 0, "before": {"value": 4.0, "unit": "mm"}, "after": {"value": 5.0, "unit": "mm"}}]}]
}}
```

Tools that write files or reach outside the project do not offer it.

## Seeing the drawing

`page.render` answers an image of the page ([ADR-0198](adr/0198-agent-visual-feedback.md),
[ADR-0300](adr/0300-agent-views-fixes-and-checkpoints.md)), every device boxed and numbered. `identifiers` names what is
numbered: `devices`, `texts`, `graphics`, `connections`, or an empty list for the plain page. The structured content lists each
number with the object's id, what it is and its box in pixels and millimetres (a connection: its longest line), the scale
(`px_per_mm`) and where the image's top left corner lies on the page. `region` (`x`, `y`, `width`, `height` in mm, `y` up)
renders a part of the page at the width asked for.

`view.render_3d` renders a layout space or a 3D harness document, by id or name, from a `viewpoint` (`front`, `top`, `sw`, …),
whole or fitted to the objects `ids`, with a number on each item. Your own 3D view stays as it is. `config.render_form` renders a
page of a component's form UI.

`view.show` brings a page up in your editor, zooms to what the agent is talking about or to a `region`, and highlights it.

## Checking and explaining

`checks.run` ([ADR-0204](adr/0204-agent-checks-and-explanation.md)) runs the checks of the project's check scheme and
answers every message with its `category`, `text`, the rule's `advice`, the `object`, the other objects involved
(`related`: both devices of a duplicate device tag), its page and position. Your own message list is not touched. Where a
message can be put right by a change, `fixes` offers it: each has a `title` and the `calls` that make it, which the agent runs
as they are, for example as a `batch`, first with `dry_run`.

`explain` says why something is what it is: a device's tag, number, cross-reference and connections; a connection's ends, the
drawing it came from, its number and where its colour and cross-section come from; a `property` of an object (typed, or
calculated from what); and with a `component` and `parameter` the formula behind a configurator value and what it read.

## The configurator

With a model open in the configurator, agents instantiate classes (`config.instantiate`), set values
(`config.set_value`), switch components on and off (`config.enable`), evaluate formulas with their trace
(`config.evaluate`) and generate the schematic (`config.generate_schematic`, which asks you first because it opens the
new project) ([ADR-0205](adr/0205-agent-configurator.md)). `config.generate_discipline` generates the 3D layout, or the text
and PLC files; both answer the message log. `config.commands` lists the commands and `config.run_command` runs one.
`config.validate` checks a formula, a form UI document or the whole model and names line and column of each problem.
`config.form_ui` and `config.set_form_ui` read and write a class's form UI document, which `seized://guidance/form-ui`
describes; one that breaks the schema is refused. Their changes are steps named after the agent in the model's
undo history too.

## Following what you do

Agents can subscribe to the project, a page, an object, your selection (`seized://selection`) and your view
(`seized://view`) and are told when they may have changed, whether you, another user or an agent changed them
([ADR-0206](adr/0206-agent-live-context.md)). HTTP clients receive the notifications on `GET /mcp` (server-sent events),
stdio clients as lines between the answers. A changed tool list is told too. `changes.since` lists what changed since a position it gave before, or since a
checkpoint.

## Prompts, guidance and long operations

The server offers prompts for a motor starter (built from this project's macros), PLC documentation, check and fix,
and building a class's configurator form ([ADR-0207](adr/0207-agent-prompts-guidance-and-long-operations.md)); agents read
the project's conventions, libraries and property catalogue from `seized://guidance/conventions`,
`seized://guidance/libraries` and `seized://guidance/properties`. A request with a progress token reports its progress:
a batch per call, a full `checks.run` per check class while the window shows it and can cancel it, and generation, reports,
exports and printing per page, report or file. `notifications/cancelled` stops any of them: what was done of the project is
taken back, and files are written only once all are ready.

## Checkpoints and review

An agent sets a checkpoint before a larger piece of work (`checkpoint.set` with a name), and can see everything since
(`checkpoint.diff`) or go back (`checkpoint.revert`) ([ADR-0203](adr/0203-checkpoints-and-review.md),
[ADR-0300](adr/0300-agent-views-fixes-and-checkpoints.md)). A checkpoint keeps a copy of the project's database in the
folder `checkpoints` of the project's data, so it lasts when the project is closed; `checkpoint.delete` removes it. After
the project was opened again it is no longer known who made which change since, so a revert asks you.

**Review agent changes** in the status bar lists every agent step since the checkpoint chosen at the top: **Accept** keeps
one, **Reject** takes it back as a step of its own (which Undo can take back in turn), and with it the agents' later steps
that cannot be without it. What later steps set stays. A step you built on yourself, or one you accepted, is never taken
back along: the rejection is refused and names it. The agent is told each decision (`notifications/message`, logger
`review`), and `checkpoint.review` lists them.

## Errors

Arguments are checked against the tool's schema before anything runs. A tool error is a result with `isError` and
`structuredContent.error` set to one of `invalid_arguments`, `unknown_tool`, `permission`, `refused`,
`dry_run_unsupported`, `failed` or `cancelled`, with a `message`. A batch is checked call by call before its first call
runs; any failure names the call by `operation` (from 1) and `tool`, and leaves the project as it was.

## Conformance

A conformance suite runs the same protocol checks over HTTP and stdio, checks results against the tools' output
schemas, and replays recorded agent sessions headless against golden projects
([ADR-0209](adr/0209-mcp-conformance.md)). A recorded session is a JSON-lines file of requests in
`crates/seized-schematic/tests/sessions/`; `bind` keeps a value from an answer, `$name` uses it later.

## Watching an agent work

Every call an agent makes is one step in the undo history, named `Agent <client>: <tool>`
([ADR-0196](adr/0196-agent-transactions.md)); one undo takes it back. A call that fails changes nothing. What an
agent just changed is drawn in the link colour on the open pages for three seconds.

A `batch` lands one call per frame, so you see it build up, and is one undo step `Agent <client>: batch`. While it
runs, a window shows its progress and holds your input, so your own edits never fall inside the agent's step;
**Cancel** there, Stop agents, or the agent's own cancellation takes back everything the batch did. A batch that
contains a call needing your confirmation is refused: such calls go alone.
