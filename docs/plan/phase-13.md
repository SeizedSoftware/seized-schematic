# Phase 13 Task Plan: AI agents and the MCP server

Small, ordered tasks, as in [`phase-11.md`](phase-11.md): each names the requirements it delivers (from
[`../spec/s5-agent-mcp.md`](../spec/s5-agent-mcp.md)), the code it touches, what it depends on, and its tests. Tests
come from the requirements' **Acceptance** lines. The roadmap's items P13.1–P13.4 ([`../ROADMAP.md`](../ROADMAP.md))
are spread over these tasks: P13.1 (the server, the live session and safety) over T13.1–T13.3; P13.2 (reading,
editing, seeing and checking the model) over T13.4–T13.9; P13.3 (configurator, live context and guidance) over
T13.10–T13.12; P13.4 (several agents, headless use and conformance) over T13.13–T13.14.

The goal is an agent that builds live: it reads the open project as typed data, changes it through the same unit of
work as the user, looks at the result, checks it, and hands it over for review, while the user watches and works in
the same window. Phase 12 is not a prerequisite; the phase can start once Phase 11's scripting and job server
(T11.50–T11.57) are in, since T13.10 drives the configurator and T13.13's headless mode reuses the job server's
headless runner.

Status: `[x]` done · `[ ]` todo · *(partial)* = the task delivers the named part; the rest is listed in the mapping below.

**Definition of done for every task:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and
`cargo test` pass; every tool and resource gets a test that drives it through an in-process MCP client on the loopback
interface (or the stdio transport) against a fixture project, asserting the structured result and the project state
after the call; every tool that edits gets an undo test and a dry-run test; every permission boundary a refusal test;
UI parts (settings page, status, confirmations, review mode) get headless `egui_kittest` tests; no test reaches beyond
the loopback interface; the change is looked at in the real app with a reference MCP client connected.

## Interpretations

* **One process, one model.** The server lives in the application process and edits the open project's unit of work.
  An out-of-process server talking to the application would need a second model copy or a chatty object protocol;
  both defeat "live". The stdio transport is a thin bridge to the running instance (or a headless one).
* **The UI thread owns the model.** egui is immediate-mode and the session is single-threaded; MCP requests are
  received on a background async runtime and executed on the application thread between frames through a queue
  (MCP-002). Headless mode runs the same queue without frames.
* **Actions first, curated tools second.** The action registry (ADR-0041, ADR-0092, ADR-0176) already describes every
  scripting operation with parameters; generating tools from it keeps agents and scripts on one API (MCP-003).
  Curated, model-aware tools (MCP-005) are added where the raw actions are too low-level for an agent to use well.
* **Safety is not a later task.** Permission profiles, confirmation and the audit log (T13.2) come before any tool
  that edits.
* **The older remote interfaces** (API-017 remote control, API-018 HTTP action endpoint) stay in Phase 12 for existing
  integrations; this phase does not depend on them.

## Architecture decisions due in this phase

| ADR | Decides | Needed by |
|---|---|---|
| ADR-0194 | The MCP server: embedded in `seized-schematic` behind a feature flag, on the official Rust MCP SDK (or a hand-written JSON-RPC layer if the SDK cannot meet the protocol revision); an async runtime on a background thread for the transports; a request queue drained on the application thread between frames and by the headless runner; Streamable HTTP on loopback with per-client bearer tokens, and stdio through `seized-schematic --mcp` attaching to the running instance of the same user over a local socket | T13.1 |
| ADR-0195 | The tool surface: one tool per scripting action, its JSON Schema generated from the action's parameters (types, enumerations, required flags) and its results from the calling context's result parameters; an opt-out flag on actions that only make sense with a dialog; curated tools named by area (`project.*`, `page.*`, `device.*`, `connect.*`, `config.*`); tool errors with stable codes; resource URIs `seized://…` with templates | T13.4 |
| ADR-0196 | Agent transactions: one tool call or batch is one undo step labelled with the session and the tool; dry runs as rolled-back transactions returning object-level diffs; named checkpoints as markers in the undo history, diffs between them, and review mode undoing rejected changes in dependency order | T13.3, T13.6, T13.7 |
| ADR-0197 | Permissions and audit: profiles (read, edit, files, external effects) checked per tool from a declared effect on each action; confirmation through MCP elicitation shown as a modal in the application; the audit log as a project-history table with export; the stop-all switch | T13.2 |
| ADR-0198 | Visual feedback: headless rendering of pages, 3D views and form pages to PNG through the existing renderers (the print path for pages, the offscreen wgpu path for 3D), identifier overlays, deterministic output for golden tests, and pointing the user's views | T13.8 |

## Execution order

1. **Slice:** T13.1 (server, ADR-0194) → T13.2 (permissions and audit, ADR-0197) → T13.3 (live session, ADR-0196) →
   T13.4 (tools from the registry, ADR-0195) → T13.5 (reading). Result: connect a coding assistant, ask it what the
   open project contains and to set a property; the change appears in the open page, is one undo step named after the
   agent, and is in the audit log.
2. **Building live:** T13.6 (editing, dry runs) → T13.7 (checkpoints and review) → T13.8 (visual feedback, ADR-0198)
   → T13.9 (checks and explanation).
3. **Configurator and context:** T13.10 → T13.11 → T13.12.
4. **Scale and proof:** T13.13 → T13.14.

---

| Task | Title | Requirements | Depends | Code |
|---|---|---|---|---|
| [x] T13.1 | MCP server and transports (ADR-0194): the server in the application behind a feature flag; Streamable HTTP on loopback with bearer tokens; stdio through `seized-schematic --mcp` attaching to the running instance or starting a headless one; the settings page (enable, port, interfaces, tokens) and the status indicator with connected sessions. AC: a reference client connects over HTTP with a token and over stdio, initialises, lists tools and reads the project tree; a request without a token is refused | MCP-001 | Phase 11 | app, store |
| [x] T13.2 | Permissions, confirmation and audit (ADR-0197): permission profiles per token; a declared effect on every action (read, edit, files, external) checked per call; confirmation through elicitation shown as a modal; the audit log with export; stop all agents. AC: a read-only session's edit is refused; deleting 200 objects asks and a refusal changes nothing; the audit log lists both calls; stop all cancels the running call and drops the queue | MCP-010 | T13.1 | core, app |
| [x] T13.3 | The live session (ADR-0196): the request queue drained on the application thread between frames; one call or batch one undo step labelled with the session and tool; changed objects highlighted; progress and cancellation of long calls. AC: three devices placed in one batch appear in the open page without reload and one undo removes them; the undo history names the agent and the tool; a cancelled long call leaves nothing changed | MCP-002 | T13.2 | core, app |
| [x] T13.4 | Tools from the action registry (ADR-0195): JSON Schemas generated from action parameters, results from calling-context results, the opt-out flag, tool-list-changed on add-in load and model open, the tool catalogue resource; a contract test over all actions. AC: every scripting action is a tool whose schema validates its parameters; loading an add-in adds a tool without reconnecting; an action without a parameter description fails the contract test | MCP-003 MCP-014~ | T13.3 | core, app |
| [x] T13.5 | Reading the model: resources for the project, page tree, pages with placed objects, objects with typed properties (units, read-only flags, references as ids), class property schemas, libraries in use; stable URIs and templates; the query tool with filters, field selection and paging. AC: on the pilot cabinet project an agent lists the pages, queries the motor-protection devices with their rated currents and reads a terminal with units; a query over 10 000 objects pages | MCP-004 | T13.4 | core, app |
| [x] T13.6 | Editing: curated tools for pages, placing symbols, devices and macros, connecting, properties with unit conversion, parts, cables and terminals, generation of connections and cross-references, renumbering; the atomic batch tool; `dry_run` on every editing tool returning object-level diffs; coded tool errors. AC: a batch whose fourth of five operations is invalid changes nothing and names operation four; the dry run of the valid batch returns its diff and leaves the project unchanged | MCP-005 | T13.5 | core, app |
| [x] T13.7 | Checkpoints and review: named checkpoints in the undo history, diffs against them, revert; review mode in the application listing an agent's changes for per-change accept or reject; undo and redo as tools limited to the session's own steps. AC: after ten changes past checkpoint "before-motor" the user rejects two and accepts eight, and the project equals the checkpoint plus the eight | MCP-011 | T13.6 | core, app |
| [x] T13.8 | Visual feedback (ADR-0198): render a page, a page region, a 3D view or a form page to PNG image content, optionally with identifier overlays; point and highlight the user's views; deterministic headless rendering with golden images. AC: an agent renders a page with identifiers, moves a device it picked from the image, renders again and sees it moved; the user's view showed the page it pointed at | MCP-006 | T13.6 | app, render |
| [x] T13.9 | Checks and explanation: project checks (all, a set, or changed since a checkpoint) as structured messages with suggested fixes; formula, form UI and model validation with positions; explaining cross-references, connections, numbering and generated values. AC: a duplicate device tag an agent created is an error naming both objects; explaining a generated value returns its formula and the parameters it read | MCP-007 | T13.7 | core, app |
| [x] T13.10 | Configurator and generation: instantiate, set parameters, enable and disable, run configurator commands, evaluate formulas with traces, generate schematic, 3D, PLC and text disciplines with their message logs, read and write form UI documents with their schema check. AC: an agent instantiates a feeder, switches its inspect option on, generates the schematic and reports the pages; `$Inspect` evaluates to true with its trace | MCP-008 | T13.6, T11.57 | core, app |
| [x] T13.11 | Live context: resource subscriptions updated by user and agent changes; the selection, open page and focused view as resources; the change feed since a checkpoint or sequence number. AC: a subscribed agent is told when the user moves a device on the page; the selection resource returns the two terminals the user selected | MCP-009 | T13.5 | core, app |
| [x] T13.12 | Prompts, guidance and long operations: prompts for a motor starter, PLC documentation, check-and-fix and a configurator form; guidance resources (project conventions, libraries with their purposes, the property catalogue); long operations as tasks with progress and cancellation. AC: the motor-starter prompt refers to the project's own macros; a full check on the pilot project reports progress and cancels cleanly | MCP-012 | T13.9 | app |
| [x] T13.13 | Several agents and headless use: sessions with their own identity, profile, checkpoints and subscriptions over one queue; `--mcp --headless <project>` for pipelines, rendering included. AC: two sessions edit different pages and the undo history names each; a scripted headless agent opens, edits, checks and saves with no window | MCP-013 | T13.11 | app, cli |
| [x] T13.14 | Conformance: the protocol conformance suite over HTTP and stdio (initialisation, tools, resources, subscriptions, prompts, progress, cancellation, elicitation); recorded agent sessions replayed headless in CI against golden projects; the remaining contract checks (output schemas against results). AC: the suite passes on both transports; the recorded motor-starter session reproduces its golden project | MCP-014 | T13.13 | app |

---

## Requirement mapping (machine-checked)

Every MCP requirement is assigned below. Check with `python3 tools/check_plan.py docs/plan/phase-13.md MCP`. A
trailing `~` marks the *remaining part* of a requirement a task only partly delivers.

```
T13.1: MCP-001
T13.2: MCP-010
T13.3: MCP-002
T13.4: MCP-003 MCP-014~
T13.5: MCP-004
T13.6: MCP-005
T13.7: MCP-011
T13.8: MCP-006
T13.9: MCP-007
T13.10: MCP-008
T13.11: MCP-009
T13.12: MCP-012
T13.13: MCP-013
T13.14: MCP-014
```
