# ADR-0312: What runs nightly, and fuzzing, audit and performance checks

**Status:** accepted (2026-12-23) · **Spec:** SYS-001, SYS-003 (T14.33)

## Context

Pull requests test Linux only, because a Windows run takes about an hour. The weekly
run for them failed five Mondays in a row before anyone looked. The loopback tests, the performance measurements and
an audit of the dependencies ran nowhere.

## Decision

* **A nightly workflow** (`nightly.yml`) tests Windows and macOS when `main` has changed since the last night, through
  the same `ci.yml` as everything else. Not before each merge: a Windows run takes about an hour, and parallel work
  merges several times a day.
* **A failing job opens an issue** assigned to the author of the commit, and its next good run closes it.
* **Hosted runners only.** The repository is public, so anybody's pull request could run code on a machine of ours: a
  fork can name a self-hosted runner in its own copy of a workflow.
* **Loopback tests** are marked `#[ignore = "needs loopback sockets"]`, have `loopback` in their name, and run in a
  step of their own, since not every machine allows sockets.
* **`cargo deny`** checks licences, sources and bans on every pull request and the advisories every night: a new
  advisory is no fault of the pull request that happens to be open. `deny.toml` lists each exception with its reason.
* **Performance** is measured weekly and compared with `tools/perf-baseline.json`, recorded on the same kind of runner.
  Only a step slower by 1.6 times and 3 ms fails, because the runner is a shared virtual machine; `perf_500_pages` also holds SYS-003's limits by itself.
* **Fuzzing** (`fuzz/`, cargo-fuzz) covers what reads files from outside, two minutes per target each week, with the
  pinned compiler. An input that fails is fixed with a test of its own next to the reader; it joins the seeds.

## What the first measurement found

Nobody had run the ignored measurements since they were written: one looked for labels that no longer exist, and a
project of 500 pages did not finish in five minutes. Every search for a page's children or for objects of a class
passed over the whole project. `Document` now files objects by class and parent, and 500 pages open in half a second.

## Consequences

* A Windows failure shows the morning after the merge, not before it. `gh workflow run CI --ref <branch>` asks earlier.
* New readers of outside files need a line in a fuzz target; nothing checks that.
