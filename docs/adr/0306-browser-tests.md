# ADR-0306: Tests of the pages in a browser

**Status:** accepted (2026-12-24) · **Spec:** CLD-027 to CLD-082 (T14.31)

## Context

The server's rules are tested through its API. Whether a page can be used, runs without an error in its script and
stays within its content policy was looked at by hand.

## Decision

**Playwright** in `crates/seized-server/browser/`, its one package pinned with a lock file. A test file starts a real
server with a data folder of its own, makes people with the operator's commands and the API, and then does what a
person does at the page. Every page fails its test on a script error or a refusal of the content policy. The project
that is published is a sample of the desktop program, backed up by the command line program.

They run on Linux in the build, with the browser the build machine has. The rules stay in the Rust tests: a browser test
is for what only a browser shows.

## Alternatives considered

* **A WebDriver client in Rust.** No Node.js, but a driver that has to match the browser, and waiting for elements by
  hand, which makes tests that fail now and then.
* **A script engine without a browser.** It has no layout, no content policy and no WebGL, which is what is in question.

## Consequences

* Node.js is needed for these tests, and for nothing else. The pages themselves still have no build step.
