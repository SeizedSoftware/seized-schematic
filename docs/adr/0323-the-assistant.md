# ADR-0323: The assistant

**Status:** accepted (2026-12-24) · **Spec:** CLD-008 (T14.30) · **Builds on:** ADR-0195, ADR-0301, ADR-0303,
ADR-0322

## Context

CLD-008 asks for an AI assistant that members of company organizations open from the services and from the program: with
several chats, ready-made prompts, and tools for the project and the data in the cloud. An AI service costs money and
sees what it is asked. This project runs no such service and sends nothing anywhere by itself.

## Decision

**The organization brings the service and the key.** The operator of a server names the AI services it may talk to
(`--assistant URL`); without one there is no assistant. An administrator of a company organization chooses one of them
and enters the model and the organization's own key. The choice of the address stays with the operator, because the
server would otherwise call any address an administrator types. The key is never shown again, is not written to the log,
and is dropped when another service is chosen, so that nobody can have it sent somewhere else.

**The server talks to the service, over one protocol.** Pages and programs only know the server. It speaks the Messages
API (`POST /v1/messages`), which several services and gateways offer, through the HTTP client it has already. There is
no client library: it would bring an asynchronous second way to the network for one request. Parameters that depend on
the model are not sent, because the organization chooses the model.

**Tools with the member's own rights.** On the server the assistant only reads: folders, files, parts databases, the
library, the catalog, published projects with their comments, orders and jobs. Each tool is a request to the server's
own API with the member's sign-in, so the roles hold without being checked a second time. An access token for one
service cannot use the assistant, which would reach the others.

**The program runs its tools itself.** A chat begun in the program also has three tools that reach the open project:
one that finds tools, one that runs one, one that reads a resource. The hundreds of tools the program has for agents
(ADR-0195) would fill each request. The chat then waits for the program, which runs the calls as it does for any agent,
with the profile "edit": arguments checked, questions before what is hard to undo, the audit log, one step to undo per
call. Only the window in which the person wrote runs them. Another one, which may have another project open, asks first.

**A chat belongs to its writer.** Administrators see no chats. Leaving the organization deletes them. A chat keeps the
instructions and tools it began with, because services refuse a conversation whose beginning changed. Calls that nobody
ran are answered with "This was not run" when the person goes on.

**Shown as text.** What the assistant writes may come from a file somebody else wrote. Links and pictures in it could
carry data away when they are opened or loaded, so neither the page nor the program makes any.

**Polled, not streamed.** The page and the program read the chat again each second while the assistant works. The answer
survives a closed window, and there is no second kind of connection.

## Limits

Messages for each member and day (100, or what the administrator sets), 60 steps for one message, 500 chats for each
member, 100,000 characters for a message, 60,000 for the result of a tool, and 32 answers in progress for the server.
A busy service is asked again a few times.

## Consequences

* The service gets the messages, and what the tools read. The page and the window say so.
* What a file says can mislead the assistant. It then can change the open project, in steps to undo, but cannot delete
  or send anything on the server or outside the project.
* An answer that was in progress when the server stops ends with a message in the chat.
* A service with another protocol needs a gateway that offers this one.
* It was tried with a simulated service only. No account at a real one was available.
