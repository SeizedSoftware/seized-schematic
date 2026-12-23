# ADR-0312: What runs nightly, and fuzzing, audit and performance checks

**Status:** accepted (2026-12-23) · **Spec:** SYS-001, SYS-003 (T14.33)

## Context

Pull requests test Linux only, because a Windows run takes about an hour. The weekly
run for them failed five Mondays in a row before anyone looked. The loopback tests, the performance measurements and
an audit of the dependencies ran nowhere.

## Decision

* **A nightly workflow** (`nightly.yml`) tests Windows and macOS when `main` has changed since the last night, through
  the same `ci.yml` as everything else. Since the amendment below this is the second look, not the first.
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

## Amended 2026-12-23: Windows before the merge, macOS right after it

On the public repository a run takes about 20 minutes on Windows and 30 on macOS, so waiting a night is no longer
needed. macOS machines are the bottleneck: in the first five hours about half of the macOS jobs were cancelled by
GitHub after 15 minutes in the queue ("The job was not acquired by Runner"), with fewer than the plan's five running at
the time. The shortage is GitHub's, so the workflows ask less often and ask again.

* **All three systems** run on every push to `main`. A pull request runs Linux, and Windows once it is ready for review.
* **macOS does not hold up a merge.** It did for one evening: pull requests waited over half an hour for a machine, ran
  into conflicts with what was merged meanwhile, and started again. All 14 macOS jobs that got a machine that day passed,
  while Windows failed 7 of 50. A pull request that touches something of macOS itself asks for a run by hand.
* **On `main`** Linux and Windows test every commit. One macOS job runs at a time and only the newest commit waits
  behind it: the tip is always tested in the end, a commit between two merges may not be.
* **`retry.yml`** asks again for a job that got no machine, up to ten attempts, as long as its commit is still the tip of
  its branch. It never repeats a job that ran: a failing test stays failed.
* **Only `main` saves a build cache**; the branches read it.
* Not Intel machines (`macos-15-intel`): the packages are built for Apple silicon.

## Amended 2026-12-23: parallel branches

A pull request can be green and without a conflict, and still break `main` with what was merged meanwhile: a changed
signature, or a translation that two branches added and git put into the file twice.

* **A file for each portion** where all of them met: `i18n/<language>/*.toml` and `docs/spec/gaps/*.md`. The program
  reads all files of a language as one. A text in two files is allowed when both translate it alike.
* **`tools/check_i18n.py`** names a key given twice within the first job of CI.
* **`ci.yml` answers the merge queue** (`merge_group`), which tests what is merged on top of the newest `main`, on Linux
  and Windows. Until the queue is switched on in the repository's settings, whoever merges checks that on their own machine.

## Consequences

* A draft shows Linux failures only. `gh workflow run CI --ref <branch>` asks for the other systems earlier.
* New readers of outside files need a line in a fuzz target; nothing checks that.
