# ADR-0322: The program and the online services

**Status:** accepted (2026-12-24) · **Spec:** CLD-003, CLD-006, CLD-018, NEWS-031, SYS-016, UI-026 (T14.30) ·
**Amends:** ADR-0146, ADR-0151, ADR-0228

## Context

The program knew the server by an address and an access token typed into the data management window. With accounts
(ADR-0301) people sign in, belong to several organizations and see only what their roles open. Computers in companies
reach the network through a proxy that may ask for a password and look into the traffic with a certificate of its own.

## Decision

**Sign-in through the browser first.** The program shows a code, opens the server's page in the browser, and waits until
the person has typed the code there. That works with every kind of account and with whatever the provider asks for. A
native account can also sign in inside the program with password and second factor, and a token still works for
machines. The sign-in's secret takes the token's place in `cloud.json`, readable by the user only; signing out ends it
at the server.

**No embedded browser.** SYS-016 describes one with an alternative engine. Google refuses sign-ins from embedded
browsers, RFC 8252 advises against them because the program could read the password, and the person's own browser
already has the password manager and the single sign-on of the operating system. So the settings choose the *browser*:
the default one, or another program when the default fails. "Delete embedded browser data" is "Delete sign-in data".
Single sign-on is a setting: with it the provider is not told to ask which account to use.

**A generated tab and a dashboard.** What the member's roles open comes from the server in the background, at start and
after a sign-in. It is a ribbon tab made anew each time, like the extensions' (UI-054): the Customize dialog does not
know it, and its command is dropped from stored layouts and toolbars. The button at the right of the command bar opens
the same commands in a window, with the notifications. A service opens in the program where it has a window here, else
its page opens in the browser. Without a network nothing is shown and nothing is reported (SYS-017).

**The role for the configurator narrows the rights** (CLD-026). The project generator asks the rights of the workplace
who is a Designer (BLD-002). While a member is signed in whose role for that service is User, they are a User there too.
A role never adds a right, and without one the generator stays as it is: the libraries are the person's own files.

**One way to the network** (`seized_cloud::network`). Every request of the program and the command line is configured
there: proxy, TLS version, log. Certificates are checked against the operating system's store, so a company's own
certificate holds. TLS below 1.2 is not built in; a version is forced by leaving out the cipher suites of the other. The
settings are a file of their own, because the tool must work when the program does not (`--network-settings`). The log
names hosts and paths without queries, and leaves out long parts of a path, which may be the secret of a link.

**The improvement program sends to the company's own server.** This program has no operator who could collect
anything, so there is nobody to ask before a server is known: the question comes with the first sign-in, once. The
specification has it "enabled until the user decides"; here nothing is sent before the answer. Counts stay in memory. At
the end of the program one request carries them, without the token, over https; out of reach they are dropped. A report
holds names of the program's own parts only: commands of scripts and add-ons are left out, and both sides refuse a report
with a value that has a space, an `@` or a path in it. The server keeps no address and only the day. Reports cannot be
read over the network; `seized-server usage` prints them.

## Consequences

* A proxy with NTLM or Kerberos is not supported; it needs a local forwarding proxy.
* The connection test counts any answer as reached, except the proxy's request for a password.
* The specification asks for a restart of the program to change the organization; signing out and in is enough.
* The portal's icons follow the background answer, so an unreachable server no longer delays the start.
