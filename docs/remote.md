# Remote control

Another program can run actions in a Seized Schematic that is open: an ERP connector, a script, an office macro.
Decision: [ADR-0223](adr/0223-remote-control.md). For AI agents use the [MCP server](mcp.md) instead.

## Switching it on

Settings, page **Remote access**:

| Setting | Meaning |
|---|---|
| **Allow remote access** | Off by default |
| **Ports** | The first free one is taken: `8080, 8090-8093`. Empty for 49152 to 65535 |
| **Interface** | `127.0.0.1`: only this computer. See [Other computers](#other-computers) |
| **Profile of your own programs** | What programs you run on this computer may do without a token from the list |

The status bar shows the address. **Stop remote access** beside it ends it until the program is started again.

On the command line:

| Parameter | Effect |
|---|---|
| `/NoRemoting` (`:1`) | Off for this session, whatever the settings and `/WebService` say |
| `/ServerPort:50000` | This port (49152 to 65535) or none. It does not switch remote access on |
| `/WebService`, `/WebService:8080`, `/WebService:http://127.0.0.1:8080/seized` | On for this session, on this port or address. An address without a port means port 80. Only `http`, and `localhost` or an IP address |

Ports below 1024 need administrator rights on Linux. Nothing has to be registered with Windows.

## Tokens and profiles

Type a name on the settings page and press **Create token**. The token is shown once. The list is the one of the MCP
server: a token works for both, and deleting its line revokes it. The third word of the line is the profile:

| Profile | May |
|---|---|
| `read` | read the project |
| `edit` (the default) | also change the open project |
| `files` | also write files inside the project folder |
| `external` | also act outside the project: other files, mail, programs, network |

[The action catalogue](actions.md) lists the actions and their parameters. Settings, rights, tokens and actions that only
open a window are not available. Every call is one undo step and is written to the
[audit log](mcp.md#the-audit-log).

## From any language: HTTP

Every request but the ping carries the header `Authorization: Bearer <token>`. A token in the address is ignored.

| Request | Answer |
|---|---|
| `GET /ping` | `<string>OK</string>`, without a token |
| `GET /action?command=…` | `<string>1:result</string>`, `<string>1</string>` for an action without a result, `<string>0:message</string>` when it failed |

`command` is the action and its parameters as on the command line, URL-encoded. Encode everything: a bare `+` means a
blank, so a device such as `+A1-K1` starts with `%2B`. curl does it:

```sh
curl -G http://127.0.0.1:49152/action \
  -H "Authorization: Bearer $TOKEN" \
  --data-urlencode "command=selectionset /TYPE:PROJECT"
```

To keep the token out of the process list, put the header into a file and give `-H @file`.

| Status | Meaning |
|---|---|
| 200 | The action was called; the text says whether it succeeded |
| 401 | The token is missing, unknown or shorter than 32 characters |
| 403 | The request comes from a web page |
| 404, 405 | No such address, or the wrong method |

## From Rust: `seized-remote`

The crate [`crates/seized-remote`](../crates/seized-remote) finds, starts and calls instances:

```rust
let server = &seized_remote::servers()[0];
let client = server.connect(Duration::from_secs(60))?;
let answer = client.execute("selectionset", [("TYPE", "PROJECT")])?;
println!("{answer:?}");
```

* `servers()` lists your own running instances with remote access, `installations()` the versions you have started at
  least once, `start()` starts one of them, hidden unless told otherwise, and connects.
* `Client::connect(url, token, timeout)` reaches any instance with a token from its settings.
* `execute` waits for the action; `execute_async` calls you back. Both give the parameters after the action, with the
  results it added.
* `select` selects pages, or objects on one page, for actions that work on the selection.

`cargo run -p seized-remote --example call -- selectionset TYPE=PROJECT` is a complete program.

The library speaks JSON, which other languages can do as well:

| Request | Body | Answer |
|---|---|---|
| `GET /info` | | `variant`, `version`, `pid`, `client`, `profile` |
| `POST /call` | `{"action": "…", "parameters": {"NAME": "value"}}` | `{"ok": true, "parameters": {…}}` or `ok` false with `error` and `message` |
| `POST /select` | `{"project": "…", "objects": ["class/id"], "add": false}` | as above |

`error` is `permission` (status 403), `unknown_action` (404), `busy` (503, an agent's batch is running),
`invalid_arguments` or `failed` (both 200).

## Without a window

`/Frame:0` starts without a visible window. A call that opens a dialog fails there, so give all parameters, and add
`/Quiet`. `app.exit` ends the program without asking. Project changes are on disk by then; unsaved edits in the
configurator workbench are lost.

## Other computers

There is no encryption. With an interface other than `127.0.0.1` the tokens and the project's data cross the network
readable, and the settings page says so. Leave the interface as it is and use an SSH tunnel:

```sh
ssh -L 49152:127.0.0.1:49152 user@workstation
```

Through the tunnel use a token from the list.

## Limits

* Actions run one after the other, on the thread that also draws the window: a long one blocks both.
* When a client gives up waiting, the action still runs to its end.
* A request has 10 seconds to arrive, 64 KB of head and 16 MB of body; 32 connections are read at once.
* `servers()` finds instances of the same user on the same computer. Their address and token are in
  `<local data folder>/seized/remote`, readable by that user only; `SEIZED_REMOTE_DIR` names another folder.
