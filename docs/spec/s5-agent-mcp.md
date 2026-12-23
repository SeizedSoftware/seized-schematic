# AI Agent Integration: the MCP Server

## Overview
Seized Schematic shall let an AI agent work in it the way an engineer does, live: read the open project, change it
through the same operations the user has, look at the result, check it, and hand it back for review, while the user
watches and keeps working in the same window. The bridge is a server speaking the Model Context Protocol (MCP), the
open protocol through which AI applications reach tools and data. This area specifies that server: how it runs, what
it exposes, how an agent's changes stay safe, reviewable and undoable, and how it is tested. It builds on the action
registry and calling contexts ([API](s4-api.md)), the automation actions ([AUTO](17-automation-actions.md)), the
property model, the project checks, the configurator's commands and formulas, and the unit of work every edit goes
through. The older remote-control service and HTTP action endpoint (API-017, API-018) stay for existing integrations;
this server is the way for agents.

## Concepts and data model

### Terms
| Term | Meaning |
|---|---|
| Agent | An MCP client driven by an AI model (a coding assistant, a chat application, an automated pipeline). |
| Agent session | One connected client: its identity, its permission profile, its checkpoints and its audit trail. |
| Tool | An operation the agent calls with JSON arguments described by a JSON Schema; it returns structured content, text and images. |
| Resource | Data the agent reads by URI (`seized://…`): the project tree, a page, an object with its properties, the selection, a check report. Resources can be subscribed to. |
| Prompt | A named, parameterised instruction template for a common engineering task, offered to the agent's user. |
| Agent transaction | The changes one tool call (or one explicit batch) makes, committed as one undo step labelled with the agent and the tool. |
| Checkpoint | A named point in the project's history an agent or the user can diff against, revert to, or accept up to. |
| Permission profile | What an agent session may do: read, edit the open project, generate and write files, run scripts and commands with side effects outside the project. |
| Dry run | A tool call evaluated inside a transaction that is rolled back; it returns what would change. |

### Principles
- **One model, one history.** The agent edits the same in-memory project the user sees, through the same unit of work. There is no second copy, no export/import round trip and no agent-only code path for edits.
- **Everything an agent does, the user can see, undo and refuse.**
- **The action registry is the API.** Every action that can be called from a script is a tool, with its parameters as a schema; curated tools add higher-level, model-aware operations on top.
- **Typed in, typed out.** Arguments and results carry object identifiers, property keys and units as the property model defines them, never display strings only.
- **Look, then act.** Rendering, checks and diffs are first-class so the agent can verify its own work.

## Requirements

### MCP-001 Embedded MCP server and transports `[ext]`
**Shall:** Seized Schematic shall host an MCP server inside the running application so that agents work on the instance the user has open.
**Details:**
- Transports: Streamable HTTP bound to the loopback interface (port from the settings, default chosen from a free port and shown in the UI), and stdio through `seized-schematic --mcp`, which attaches to a running instance of the same user, or starts a headless instance on the given project when none runs.
- The HTTP transport requires a bearer token per client, created and revoked in the settings; nothing is reachable from other machines unless the user binds another interface explicitly, with a warning.
- The server implements the current stable MCP revision: initialisation with capability negotiation, tools (with output schemas and structured content), resources (with templates and subscriptions), prompts, progress and cancellation notifications, logging, and elicitation for confirmations.
- Off by default. A status area shows whether the server runs, its address and the connected agent sessions.
**UI:** Settings page "AI agents (MCP)": enable, port, interfaces, tokens, permission profiles; a status indicator with the connected sessions.
**Acceptance:** Enable the server, connect a reference MCP client over HTTP with a token and over stdio; both list tools and read the project tree of the open project; a request without a token is refused.

### MCP-002 Live session model `[ext]`
**Shall:** Seized Schematic shall apply agent requests to the open project between UI frames, one at a time, so the user sees each change as it happens.
**Details:**
- Requests are queued and executed on the application's thread in arrival order; a long operation reports progress and can be cancelled by the agent or the user.
- Every change goes through the unit of work; one tool call is one undo step labelled `Agent <name>: <tool>`; an explicit batch is one step.
- The user may keep editing; user edits and agent calls never interleave inside one step.
- Changed objects are highlighted briefly in the open views; the agent's current focus (page, objects) can be shown to the user.
**Acceptance:** While the user has a page open, an agent places three devices in one batch: the page shows them without reload, one undo removes all three, and the undo history names the agent and the tool.

### MCP-003 Tools from the action registry `[ext]`
**Shall:** Seized Schematic shall expose every action marked for scripting as an MCP tool, with a JSON Schema generated from its parameter definitions.
**Details:**
- Tool name = action id (`config.set_value`, …); description, parameter names, types, required flags and enumerations come from the action definition; results carry the calling context's result parameters as structured content.
- An action is offered to agents unless its definition opts out (UI-only actions such as opening a dialog).
- When actions are added or removed (an add-in loads, a model with commands opens), the server sends a tool-list-changed notification.
- A tool catalogue resource lists every tool with its schema and the spec requirement it serves.
**Acceptance:** Every scripting action appears as a tool whose schema validates the calling context's parameters; loading an add-in that registers an action makes a new tool appear without reconnecting.

### MCP-004 Reading the model `[ext]`
**Shall:** Seized Schematic shall let an agent read the project as typed data: its structure, its pages and the properties of every object.
**Details:**
- Resources: project summary, page tree, a page with its placed objects, an object with all properties (keys, types, units, values, read-only flags), the property schema of a class, the parts and symbol libraries in use, the configurator model.
- URIs are stable for the life of an object (`seized://project/object/<id>`), with templates for pages, objects and classes.
- A query tool finds objects by class, property values, page, device tag or text, with paging and field selection, so large projects never return everything at once.
- Values are returned as typed JSON (numbers with their unit, references as object ids) next to their display text.
**Acceptance:** On the pilot cabinet project an agent lists the pages, queries every motor-protection device with its rated current, and reads one terminal's properties with units; a query over 10 000 objects returns pages of results.

### MCP-005 Editing the model `[ext]`
**Shall:** Seized Schematic shall give agents model-aware editing tools for the common engineering operations, beyond the raw actions.
**Details:**
- Create, rename, move and delete pages; place symbols, devices and macros at coordinates or relative to other objects; connect and disconnect; set and clear properties with unit conversion; assign parts; create cables and terminals; generate connections and cross-references; renumber.
- A batch tool applies a list of operations atomically: all succeed or none is committed, and the error names the failing operation.
- Every editing tool and the batch accept `dry_run`, which applies the changes in a transaction that is rolled back and returns the object-level diff instead.
- Errors are tool errors with a machine-readable code and the offending argument, never silent partial changes.
**Acceptance:** A batch of five operations whose fourth is invalid changes nothing and names operation four; the same batch as a dry run without the invalid operation returns a diff listing the created objects and changed properties, and the project is unchanged.

### MCP-006 Visual feedback `[ext]`
**Shall:** Seized Schematic shall let an agent see what it built.
**Details:**
- Render a page, a region of a page, a 3D layout view or a form UI page to an image returned as image content, at a requested size, optionally with object identifiers overlaid so the agent can refer to what it sees.
- Point an open view at a page, objects or a region, and highlight objects for the user, so agent and user look at the same thing.
- Rendering is headless and deterministic: the same project gives the same image.
**Acceptance:** An agent renders a page with identifiers overlaid, picks a device from the image by its identifier, moves it, renders again and the device is at the new place; the user's view showed the page the agent pointed it at.

### MCP-007 Checks, diagnostics and explanation `[ext]`
**Shall:** Seized Schematic shall give agents the checks and diagnostics a user has, as structured results.
**Details:**
- Run the project checks (all, a check set, or the objects changed since a checkpoint) and return each message with its severity, code, objects and a suggested fix where the check has one.
- Validate formulas, form UI documents and configurator models with line and column.
- Explain an object: why a cross-reference, a connection, a numbering or a generated value is what it is (the rule, the formula, the source objects).
**Acceptance:** After an agent creates two devices with the same device tag, the changed-objects check returns the duplicate as an error naming both objects; explaining a generated value returns the formula and the parameters it read.

### MCP-008 Configurator and generation `[ext]`
**Shall:** Seized Schematic shall let agents drive the configurator: read and change the configuration, evaluate formulas, and generate projects.
**Details:**
- Instantiate components, set parameters, enable and disable, run configurator commands, evaluate a formula on a component and inspect its evaluation trace.
- Generate the schematic, the 3D layout, the PLC and text disciplines; return what was generated and the message log.
- Read and write form UI documents with their schema check, so an agent can build the forms users configure with.
**Acceptance:** An agent instantiates a feeder, switches its inspect option on, generates the schematic and reports the generated pages; evaluating `$Inspect` on the feeder returns true with its trace.

### MCP-009 Live change notifications and shared context `[ext]`
**Shall:** Seized Schematic shall keep an agent's view of the project current while the user works.
**Details:**
- Subscribed resources send updates when the objects behind them change, from the user or another agent.
- The user's selection, open page and focused view are resources, so the user can point at something and ask the agent about "this".
- A change feed tool returns the changes since a checkpoint or sequence number, object-level and compact.
**Acceptance:** An agent subscribed to a page receives an update when the user moves a device on it; reading the selection resource after the user selects two terminals returns those two terminals.

### MCP-010 Permissions, confirmation and audit `[ext]`
**Shall:** Seized Schematic shall restrict what an agent may do to its session's permission profile, ask the user before anything hard to undo, and record everything.
**Details:**
- Profiles: read-only; edit the open project; generate and write files inside the project folder; run scripts and commands with effects outside the project (file system, mail, external programs, network).
- Deleting more than a configured number of objects, overwriting files, closing or switching projects, and anything outside the profile ask the user through an elicitation shown in the application; a refusal is a tool error the agent sees.
- An agent can never change its own profile, the server settings or the tokens.
- An audit log records every call: session, tool, arguments, result summary, duration, undo step; it is kept with the project's history and can be exported.
- The user can stop all agents at once; a stopped session's queued calls are dropped and its running call cancelled.
**Acceptance:** A read-only session's edit is refused with a permission error; an edit session's request to delete 200 objects shows a confirmation, and refusing it leaves the project unchanged; the audit log lists both calls.

### MCP-011 Checkpoints, review and undo `[ext]`
**Shall:** Seized Schematic shall let the user and the agent work in reviewable steps.
**Details:**
- Create named checkpoints; diff the project against a checkpoint (objects created, deleted and changed with old and new property values); revert to a checkpoint.
- Review mode: an agent's changes since a checkpoint are listed for the user, who accepts or rejects them per change or all at once; rejected changes are undone in dependency order.
- Undo and redo are tools too, limited to the session's own steps unless the user allows more.
**Acceptance:** An agent makes ten changes after checkpoint "before-motor"; the diff lists them; the user rejects two in review mode and accepts the rest; the project equals the checkpoint plus the eight accepted changes.

### MCP-012 Prompts, guidance and long operations `[ext]`
**Shall:** Seized Schematic shall help an agent plan engineering work, not only execute calls.
**Details:**
- Prompts for common tasks: create a motor starter circuit, document a project's PLC, check and fix a project, build a configurator form for a class.
- Guidance resources: the conventions of the open project (device-tag structure, page structure, standards), the symbol and macro libraries with what each item is for, and the property catalogue with meanings and units.
- Long operations (generation, reports, checks over large projects) run as tasks with progress notifications and cancellation.
**Acceptance:** The motor-starter prompt lists its arguments and yields instructions referring to the project's actual macros; a full project check on the pilot project reports progress and can be cancelled midway, leaving nothing changed.

### MCP-013 Multiple agents and headless operation `[ext]`
**Shall:** Seized Schematic shall serve several agent sessions at once and run agents without a window.
**Details:**
- Each session has its own identity (shown in the status area and the undo history), profile, checkpoints and subscriptions; calls from all sessions share the one queue of MCP-002.
- Headless mode (`seized-schematic --mcp --headless <project>`) serves the same tools and resources without a GUI, for pipelines and tests; rendering works headless.
**Acceptance:** Two sessions edit different pages of one project; the undo history names each; in headless mode a scripted agent opens a project, edits, checks and saves, with no window created.

### MCP-014 Conformance and contract tests `[ext]`
**Shall:** Seized Schematic shall test the server against the protocol and keep tools and actions in step.
**Details:**
- A conformance suite exercises initialisation, tools, resources, subscriptions, prompts, progress, cancellation and elicitation over both transports.
- A contract test fails when an action offered to agents lacks a schema, a description or a test, or when a tool's output schema and its results disagree.
- Scripted agent sessions (recorded call sequences with expected results) run in CI headless against fixture projects.
**Acceptance:** The conformance suite passes over HTTP and stdio; removing an action's parameter description makes the contract test fail; the recorded motor-starter session reproduces its golden project.
