"""Verify that a phase plan's mapping block assigns every requirement of the given prefixes exactly once.

Usage: python3 tools/check_plan.py docs/plan/phase-0-1.md UI PRJ PAGE PDAT SYS
       python3 tools/check_plan.py docs/plan/phase-2.md GED --inherit docs/plan/phase-0-1.md "Phase 2"
       python3 tools/check_plan.py docs/plan/phase-3.md DEV EDT FUN FDEF MD \
           --inherit docs/plan/phase-0-1.md "Phase 3" --inherit docs/plan/phase-2.md "Phase 3"

With --inherit (repeatable), every requirement an earlier plan assigns to the named destination (a mapping line
starting with it) must also be assigned in this plan, plain or as a remainder.

The newest plan is also checked against the gap ledger, section 8 of docs/spec/KNOWN-GAPS.md with its rows in
docs/spec/gaps/, so that a known gap cannot be counted as delivered: every row there is `Decided` or `Open T14.n: IDs`; an
open row is in the file of its task (t14-n.md); that task is in the plan and not ticked, and the plan's mapping has each of its IDs under that task. The plan may list rows that have no state yet, under
"## Gap rows without a state" by task; they pass while that task is open.
"""
import glob
import os
import re
import sys

from plan_mapping import mapping, tasks

args = sys.argv[1:]
inherits = []
while "--inherit" in args:
    at = args.index("--inherit")
    inherits.append((args[at + 1], args[at + 2]))
    del args[at : at + 3]
plan, prefixes = args[0], args[1:]


plan_dir = os.path.dirname(os.path.abspath(plan))
spec_dir = os.path.join(plan_dir, "..", "spec")
spec_ids = set()
for f in glob.glob(os.path.join(spec_dir, "*.md")):
    for line in open(f, encoding="utf8"):
        m = re.match(r"^#{2,4} +([A-Z][A-Z0-9]{1,5}-\d{3})\b", line)
        if m:
            spec_ids.add(m.group(1))
ids = {i for i in spec_ids if i.split("-")[0] in prefixes}


def newest_plan():
    """The plan of the highest phase; phase-0-1.md covers 0 and 1."""
    plans = glob.glob(os.path.join(plan_dir, "phase-*.md"))
    return max(plans, key=lambda p: int(re.findall(r"\d+", os.path.basename(p))[-1]))


def ledger_rows():
    """(file name, line number, cells) of every row of the gap ledger. A `|` inside a cell is escaped as `\\|`."""
    # A row merged into the old table would be checked by nobody.
    ledger = [os.path.join(spec_dir, "KNOWN-GAPS.md"), *sorted(glob.glob(os.path.join(spec_dir, "gaps", "*.md")))]
    for path in ledger:
        inside = os.path.basename(path) != "KNOWN-GAPS.md"
        for n, line in enumerate(open(path, encoding="utf8"), 1):
            if line.startswith("## "):
                inside = line.startswith("## 8.")
            elif inside and line.startswith("|") and not re.match(r"\| Where \||\|-", line):
                yield os.path.basename(path), n, [c.strip() for c in re.split(r"(?<!\\)\|", line.strip().strip("|"))]


def row_name(where):
    """How a plan names a row: its first requirement and its subject, `CAB-045 (routing)`."""
    m = re.match(r"([A-Z][A-Z0-9]+-\d{3}).*?\((.*)\)$", where)
    return f"{m.group(1)} ({m.group(2)})" if m else where


def stateless_rows(text):
    """{row name: task} of the plan's section "Gap rows without a state"."""
    section = re.search(r"^## Gap rows without a state\n(.*?)(?=^## |\Z)", text, re.S | re.M)
    out = {}
    for task, names in re.findall(r"^\*\*(T\d+\.\d+)\*\*: (.*?)\.$", section.group(1) if section else "", re.S | re.M):
        for name in re.split(r"; (?=[A-Z][A-Z0-9]+-\d{3} \()", " ".join(names.split())):
            out[name] = task
    return out


def ledger_errors():
    """What is wrong between the gap ledger and the plan, and a summary line."""
    text = open(plan, encoding="utf8").read()
    done = tasks(plan)
    assigned = {(dest, rid) for dest, rid, _ in mapping(plan)}
    waiting = stateless_rows(text)
    errors, count = [], {"decided": 0, "open": 0, "without a state": 0}
    for file, n, cells in ledger_rows():
        name = row_name(cells[0])
        at = f"{file}:{n} {name}:"
        if file == "KNOWN-GAPS.md":
            errors.append(f"{at} rows belong in docs/spec/gaps/")
        if len(cells) == 2:
            count["without a state"] += 1
            if name not in waiting:
                errors.append(f"{at} no state")
            elif done.get(waiting[name], True):
                errors.append(f"{at} no state, and {waiting[name]} is done or not in the plan")
            continue
        if len(cells) != 3:
            errors.append(f"{at} {len(cells)} cells instead of 3")
            continue
        if cells[2] == "Decided":
            count["decided"] += 1
            continue
        m = re.fullmatch(r"Open (T\d+\.\d+):((?: [A-Z][A-Z0-9]+-\d{3})+)", cells[2])
        if not m:
            errors.append(f"{at} state is neither `Decided` nor `Open T14.n: IDs`: {cells[2]}")
            continue
        count["open"] += 1
        task = m.group(1)
        own = task.lower().replace(".", "-") + ".md"
        if file != own:
            errors.append(f"{at} open for {task}, so it belongs in {own}")
        if done.get(task, True):
            errors.append(f"{at} open, but {task} is done or not in the plan")
        for rid in m.group(2).split():
            if rid not in spec_ids:
                errors.append(f"{at} {rid} is not in the specification")
            elif (task, rid) not in assigned:
                errors.append(f"{at} {rid} is open, but the mapping has no {rid}~ under {task}")
    if not any(count.values()):
        errors.append("docs/spec/gaps: no rows found")
    return errors, "gap ledger: " + "  ".join(f"{k}: {v}" for k, v in count.items())

seen, rest = {}, {}
for dest, rid, remainder in mapping(plan):
    (rest if remainder else seen).setdefault(rid, []).append(dest)

missing = sorted(ids - set(seen))
dupes = {k: v for k, v in seen.items() if len(v) > 1}
# Remainders of other prefixes belong to requirements an earlier plan owns (see --inherit).
orphan = sorted(k for k in rest if k not in seen and k.split("-")[0] in prefixes)
unknown = sorted(k for k in seen if k not in ids and k.split("-")[0] in prefixes)
print(f"in scope: {len(ids)}  assigned: {len(set(seen) & ids)}  missing: {len(missing)}  "
      f"duplicates: {len(dupes)}  unknown: {len(unknown)}")
for m in missing:
    print("MISSING", m)
for k, v in dupes.items():
    print("DUPLICATE", k, v)
for u in unknown:
    print("UNKNOWN", u)
for o in orphan:
    print("REMAINDER WITHOUT OWNER", o)
dropped = []
for earlier, dest_prefix in inherits:
    handed = {rid for dest, rid, _ in mapping(earlier) if dest.startswith(dest_prefix)}
    lost = sorted(handed - set(seen) - set(rest))
    print(f"inherited from {earlier} ({dest_prefix}): {len(handed)}  not assigned: {len(lost)}")
    for d in lost:
        print("INHERITED BUT NOT ASSIGNED", d)
    dropped += lost
gaps = []
if os.path.samefile(plan, newest_plan()):
    gaps, summary = ledger_errors()
    print(summary)
    for g in gaps:
        print("GAP", g)
sys.exit(1 if missing or dupes or unknown or orphan or dropped or gaps else 0)
