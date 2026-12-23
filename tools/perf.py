"""Runs the performance measurements and compares them with the recorded baseline (ADR-0312).

Usage: python3 tools/perf.py            compare; exits 1 when something got slower
       python3 tools/perf.py --record   write the measurements as the new baseline

The measurements are the ignored `perf_` tests, which print lines like `tree view: 0.4 ms per frame`.
The baseline belongs to the kind of runner that nightly.yml uses, and is recorded there: only
times measured on the same kind of machine compare.
"""
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BASELINE = os.path.join(ROOT, "tools", "perf-baseline.json")
RUNS = 3
# Slower than the baseline by this factor and by this many milliseconds counts: the runner is a
# shared virtual machine, and a measurement of a tenth of a millisecond doubles by chance.
FACTOR = 1.6
MARGIN_MS = 3.0
LINE = re.compile(r"^(?:test \S+ \.\.\. )?(.+): (\d+(?:\.\d+)?) ms(?: per frame)?$")


def measure():
    """The best of several runs by name: noise only ever adds time."""
    best = {}
    for _ in range(RUNS):
        for package in ("seized-core", "seized-schematic"):
            out = subprocess.run(
                ["cargo", "test", "--release", "-p", package, "--lib", "--",
                 "--ignored", "--nocapture", "--test-threads=1", "perf_"],
                cwd=ROOT, stdout=subprocess.PIPE, text=True, check=True,
            ).stdout
            found = [m for m in map(LINE.match, out.splitlines()) if m]
            if not found:
                sys.exit(f"{package}: no measurement found")
            for m in found:
                ms = float(m[2])
                best[m[1]] = min(ms, best.get(m[1], ms))
    return best


now = measure()
if "--record" in sys.argv[1:]:
    with open(BASELINE, "w", encoding="utf8") as f:
        json.dump(now, f, indent=2, ensure_ascii=False)
        f.write("\n")
    sys.exit()

# For recording a new baseline from the log of a run on the runner.
print(json.dumps(now, ensure_ascii=False))
if not os.path.exists(BASELINE):
    sys.exit("No baseline yet: save the line above as tools/perf-baseline.json")
with open(BASELINE, encoding="utf8") as f:
    before = json.load(f)
slower = []
print(f"{'ms':>10} {'baseline':>10}")
for name, ms in now.items():
    was = before.get(name)
    mark = ""
    if was is not None and ms > was * FACTOR and ms > was + MARGIN_MS:
        slower.append(name)
        mark = "  SLOWER"
    print(f"{ms:10.1f} {'new' if was is None else format(was, '.1f'):>10}  {name}{mark}")
gone = sorted(set(before) - set(now))
if gone:
    sys.exit("No longer measured, record the baseline again: " + ", ".join(gone))
if slower:
    sys.exit("Slower than the baseline: " + ", ".join(slower))
