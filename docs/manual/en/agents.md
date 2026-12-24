# AI agents

An AI agent is a program outside Seized Schematic, for example a coding assistant or a chat application, that works on your open project through an interface called MCP. The interface is switched off until you switch it on. You decide what an agent may do, and you can review and take back its changes.

## Basics

<a id="agent-idea"></a>
### How agents work in the program

The agent sees the project as you do: pages, devices, connections and messages. What it changes appears on your screen at once. Each call is one undo step that carries the name of the agent.

The program itself contains no AI and sends nothing anywhere, unless your organization has set up [the assistant](collaboration.md#assistant). What the agent reads, however, goes to the service the agent uses. Check whether your project may go there before you connect one.

<a id="agent-rights"></a>
### What an agent may do

| Profile | The agent may |
|---|---|
| `read` | read the project |
| `edit` | also change the open project |
| `files` | also write files in the folder of the project |
| `external` | also reach outside the project: other files, mail, programs, network |

A new client gets `edit`. An agent cannot change its own rights or the settings.

## Proceed as follows

<a id="agent-connect"></a>
### Connect an agent

1. Open the settings, page **AI agents (MCP)**, and switch on **Run the MCP server**.
2. Type a name for the client and click **Create token**. The token is shown once. Copy it: the settings keep only a hash, from which nobody can read it.
3. In the agent enter the address from the status bar, for example `http://127.0.0.1:50123/mcp`, and the token.

Many agents can start the program themselves. The command for them is `seized-schematic --mcp project.ssch`.

To withdraw a client's access, delete its line in the list of tokens.

<a id="agent-request"></a>
<!-- help: Agent request; #agent_batch -->
### Answer a request

If an agent wants to delete many objects, replace files or leave the open project, a window asks you first. **Allow** runs it, **Refuse** answers the agent with an error. A window with a progress bar shows longer work, and you can cancel it.

**Stop agents** in the status bar ends all sessions at once.

<a id="agent-sessions"></a>
<!-- help: Connected agents -->
### See who is connected

1. Click the MCP entry in the status bar.
2. The list names each connected agent, its program, its profile and its last call. Click the page to see what it worked on.
3. Switch on **Follow** and the program opens the pages the agent works on.
4. **End session** disconnects an agent. To keep it out, delete its token too.

<a id="agent-review"></a>
<!-- help: Review agent changes -->
### Review the changes of an agent

1. Click **Review agent changes** in the status bar.
2. Choose the checkpoint to start from. Agents set checkpoints before larger work; the newest is chosen first.
3. The list names each step since that checkpoint and how many objects it changed.
4. **Accept** keeps a step, **Reject** takes it back. **Accept all** and **Reject all** decide about the whole list.

A rejected step takes the agents' later steps that build on it along, for example a change to a device the step had placed. If you built on the step yourself, the program does not reject it and names your step. The agent is told what you decided. **Undo** takes a rejection back.

Checkpoints are saved with the project. The undo history shows them between the steps.

## Reference

<a id="agent-log"></a>
### The log

Every call is written to `agent-audit.jsonl` in the folder of the project: time, client, tool, arguments, result and undo step. The command `mcp.export_audit` writes it as a CSV file, from a script or the command line.
