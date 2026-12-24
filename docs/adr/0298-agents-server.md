# ADR-0298: The agents' server and what it offers

**Status:** accepted (2026-12-23) · **Spec:** MCP-002, MCP-003, MCP-009, MCP-010, MCP-014 (T14.29) · **Amends:** ADR-0194,
ADR-0195, ADR-0196, ADR-0197, ADR-0206

## Context

The first version of the MCP server (phase 13) left gaps that showed in use. Tokens lay in the settings as plain text.
The bridge's token lay in the configuration folder, which several users can share. A call that came while a batch ran
was refused. A stdio client heard notifications only after its next request, and nobody could confirm a call there.
Every action scripts may call was a tool, so an agent was offered hundreds that only open a window, and the profile an
action needs was guessed from the names of its parameters. Only deletions asked the user first.

## Decision

* **Tokens are kept as hashes.** A line of `user.mcp.tokens` is `name sha256:<hash> profile`. The token is shown once,
  when it is made. A token typed into the list, or left from an older version, is replaced by its hash when the server
  starts. The tokens have 128 random bits, so a plain SHA-256 cannot be searched and no slow hash is needed.
* **The announcement is the user's own.** Port and bridge token of a running instance are in `agents/<port>.json` in the
  user's local data folder, as remote control does it (ADR-0223), no longer in `mcp.json` of the configuration.
* **Calls wait their turn.** A call that comes while a batch runs is held and runs after it. Only remote control, which
  holds no connection open for it, still gets "busy".
* **stdio is a full session.** The bridge follows the running instance's stream and writes each notification as it comes; a
  cancellation overtakes the request it is about; the session ends with the client. A headless instance asks its client
  through MCP elicitation when the client offers it, and refuses the call when it does not.
* **The user sees who is connected.** The MCP entry of the status bar opens a list: client, program, profile, last call and the
  page of it. "Follow" opens the pages an agent works on, "End session" ends it.
* **Every action is reviewed.** `mcp_offer.rs` lists what each action does, read from its handler and from a run without
  parameters: it only shows something at the window, reads, edits the open project, or reaches outside it. The first kind is not
  offered to agents. An action can also say so itself (`.effect(…)`, `.ui_only()`), which new ones should. An action of a script or
  plug-in that says nothing may do anything, so it needs the `external` profile.
* **Parameters have types.** Truth values, whole numbers, numbers and object ids are typed in the schemas and written as
  the text the action reads. Remote control keeps sending texts.
* **Leaving a project and replacing files ask.** So does a `PROJECTNAME` that names another project than the open one. For a
  folder that is not empty the question says that files may be replaced; for an action whose target a scheme names, that the
  scheme decides. Remote control is not asked: the program that calls has decided.
* **An answer says when it is not the end.** `waits_for_user` tells the agent that the action opened a dialog.
* **The contract is tested.** One test fails for an action nobody reviewed and for a name no action has. Another runs every
  reading and editing action as an agent does and compares the answer with its schema.

## Alternatives considered

* **The operating system's key store for the tokens.** The program only has to check a token, never to show it again, so
  there is nothing worth keeping secret. A key store needs one implementation per system, is not there on a
  server without a session, and would still hold a usable token.
* **Declaring the effect at each of the 780 registrations.** The same facts, spread over every module and mixed into the
  work of everyone who edits them. The review is a table one person can read; a declaration still wins over it.
* **Keeping the window actions as tools that answer "opened a dialog".** They make up more than half of the list. An agent
  reads the list before it works and picks from it, so each one costs attention and leads nowhere.

## Consequences

* A client of an older version keeps its token. A copy of `mcp.json` is useless: remove it by hand if you like.
* A program using remote control needs the `external` profile for actions that write files, also where the old guess took them
  for edits (generating from the configurator, for example).
* The question about files cannot name them when a scheme or a folder decides, and it does not look into an archive.
* Whoever adds an action says what it does, or the contract test names it.
