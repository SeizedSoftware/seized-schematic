"""Measure implementation progress against the specification and the phase plans.

Usage: python3 tools/progress.py            # Markdown summary (as used in README.md)
       python3 tools/progress.py --areas    # also a table per spec area (requirement prefix)
       python3 tools/progress.py --readme   # rewrite README.md's badge and progress blocks in place
       python3 tools/progress.py --site     # the progress file for seizedsoftware.com (see site() below)

Inputs (paths relative to the repository root):
- docs/spec/*.md: every numbered requirement is a heading `### PREFIX-NNN Title`.
- docs/plan/phase-*.md: task tables (`| [x] T3.5 | ...` done, `| [ ] T3.17 | ...` open) and the machine-checked
  "Requirement mapping" block (see tools/check_plan.py). In the mapping, `ID` names the task or phase that owns a
  requirement and `ID~` the remaining part of a requirement that a task only partly delivers.

Classification of every requirement in the spec:
- delivered: a done task owns it, and no part of it is still assigned to an open task or a later phase;
- partial: a done task owns it but a remainder (`~`) is still open, or only a remainder of it is done;
- not started: everything else (owned by an open task, handed to a later phase, or not in any plan yet).

A destination like "Phase 2 (...)" in an earlier plan is a hand-over to a phase that has its own plan file; that plan
assigns the requirement again (tools/check_plan.py --inherit checks this), so only the later assignment counts.
"""
import glob
import os
import re
import subprocess
import sys

from plan_mapping import mapping, tasks

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
SPEC = os.path.join(ROOT, "docs", "spec")
PLANS = sorted(glob.glob(os.path.join(ROOT, "docs", "plan", "phase-*.md")))
ROADMAP = os.path.join(ROOT, "docs", "ROADMAP.md")


def spec_ids():
    """{requirement ID: tag (core, ext or later)} for every requirement in the spec, in file order."""
    ids = {}
    for f in sorted(glob.glob(os.path.join(SPEC, "*.md"))):
        for line in open(f, encoding="utf8"):
            m = re.match(r"^### ([A-Z][A-Z0-9]{1,5}-\d{3})\b.*?(?:`\[(core|ext|later)\]`)?\s*$", line)
            if m:
                ids.setdefault(m.group(1), m.group(2) or "untagged")
    return ids


def phase_of(task):
    return int(task[1:].split(".")[0])


def planned_phases():
    """{phase number: the requirement IDs its task plan maps (to its tasks, or on to a later phase)} for every phase
    with a task plan file (phase-0-1.md covers 0 and 1)."""
    out = {}
    for p in PLANS:
        own = {rid for _, rid, _ in mapping(p)}
        for n in re.findall(r"\d+", os.path.basename(p)):
            out.setdefault(int(n), set()).update(own)
    return out


def roadmap_items():
    """{phase number: (title, done, total)} of the roadmap's phases and their P-items."""
    out, names, phase = {}, {}, None
    for line in open(ROADMAP, encoding="utf8"):
        m = re.match(r"^## Phase (\d+): ([^(\[]+)", line)
        if m:
            phase = int(m.group(1))
            names[phase] = m.group(2).strip()
        m = re.match(r"^- \[([ x])\] \*\*P\d", line)
        if m and phase is not None:
            d, t = out.get(phase, (0, 0))
            out[phase] = (d + (m.group(1) == "x"), t + 1)
    return {ph: (names[ph], *out.get(ph, (0, 0))) for ph in names}


def bar(frac, width=20):
    full = round(frac * width)
    return "█" * full + "░" * (width - full)


def measure():
    """Every number the progress reports are built from, as a dict (see the keys below)."""
    tags = spec_ids()
    ids = list(tags)
    status = {}
    for p in PLANS:
        status.update(tasks(p))
    planned = planned_phases()

    owner_done, rem_done, open_part = set(), set(), set()
    for p in PLANS:
        for dest, rid, remainder in mapping(p):
            m = re.match(r"^(T\d+\.\d+)$", dest) or re.match(r"^Phase [^(]*\((T\d+\.\d+)\b", dest)
            if m:
                done = status.get(m.group(1), False)
            else:
                ph = re.match(r"^Phase (\d+)", dest)
                if ph and rid in planned.get(int(ph.group(1)), ()):
                    continue  # handed over to a phase whose own plan assigns it again
                # A later phase without a task plan yet, or whose plan leaves it out (parked): still open.
                done = False
            if done:
                (rem_done if remainder else owner_done).add(rid)
            else:
                open_part.add(rid)

    delivered = {r for r in ids if r in owner_done and r not in open_part}
    partial = {r for r in ids if (r in owner_done and r in open_part) or (r not in owner_done and r in rem_done)}

    per_phase = {}
    for t, done in status.items():
        d, n = per_phase.get(phase_of(t), (0, 0))
        per_phase[phase_of(t)] = (d + done, n + 1)

    prefixes = []
    for r in ids:
        if r.split("-")[0] not in prefixes:
            prefixes.append(r.split("-")[0])

    return {
        "ids": ids,  # every requirement ID, in spec order
        "tags": tags,  # {ID: core, ext, later or untagged}
        "delivered": delivered,
        "partial": partial,
        "per_phase": per_phase,  # {phase: (tasks done, tasks)} for phases with a task plan
        "roadmap": roadmap_items(),  # {phase: (title, items done, items)}
        "prefixes": prefixes,  # requirement prefixes (spec areas), in spec order
    }


def counts(m, ids):
    """(delivered, partial, total) among `ids`."""
    return sum(r in m["delivered"] for r in ids), sum(r in m["partial"] for r in ids), len(ids)


def markdown(m):
    """(badge text, summary lines, per-area lines) for README.md."""
    ids, tags = m["ids"], m["tags"]
    nd, np_, total = counts(m, ids)
    rest = total - nd - np_

    def pct(n):
        return f"{100 * n / total:.1f} %"

    badge = f"{nd} of {total} delivered".replace(" ", "%20")
    out = [
        f"`{bar(nd / total)}` **{pct(nd)}** delivered  ",
        f"`{bar((nd + np_) / total)}` **{pct(nd + np_)}** delivered or partially delivered",
        "",
        "| Requirements in the spec | Count | Share |",
        "|---|---:|---:|",
        f"| Delivered | {nd} | {pct(nd)} |",
        f"| Partially delivered | {np_} | {pct(np_)} |",
        f"| Not started | {rest} | {pct(rest)} |",
        f"| **Total** | **{total}** | |",
        "",
        "| By spec tag | Delivered | Partial | Total |",
        "|---|---:|---:|---:|",
    ]
    for tag, label in (("core", "`[core]` (needed for a usable v1)"), ("ext", "`[ext]` (extension modules)"),
                       ("later", "`[later]` (optional, integration)")):
        d, p, n = counts(m, [r for r in ids if tags[r] == tag])
        out.append(f"| {label} | {d} | {p} | {n} |")
    out.append("")

    per_phase, road = m["per_phase"], m["roadmap"]
    out += ["| Phase | | Tasks done | |", "|---:|---|---:|---|"]
    for ph in sorted(set(per_phase) | set(road)):
        name = road[ph][0] if ph in road else ""
        if ph in per_phase:
            d, n = per_phase[ph]
            out.append(f"| {ph} | {name} | {d} / {n} | `{bar(d / n, 10)}` |")
        else:
            out.append(f"| {ph} | {name} | – | {road[ph][2]} roadmap items, not yet broken into tasks |")

    titles = {}
    for line in open(os.path.join(SPEC, "README.md"), encoding="utf8"):
        mt = re.match(r"^\| \[([^\]]+)\]\([^)]*\) \| `([A-Z0-9]+)` \|", line)
        if mt:
            titles[mt.group(2)] = mt.group(1)
    areas = ["| Area | Prefix | Delivered | Partial | Total |", "|---|---|---:|---:|---:|"]
    for pre in m["prefixes"]:
        d, p, n = counts(m, [r for r in ids if r.startswith(pre + "-")])
        if d or p:
            areas.append(f"| {titles.get(pre, '')} | `{pre}` | {d} | {p} | {n} |")
    return badge, out, areas


# The public capability map on seizedsoftware.com. The spec's areas are internal working titles, so the site
# never shows them, their titles or their prefixes: it shows these capabilities of
# electrical CAD as a category, in our own words, each the sum of the spec areas listed. Every prefix in the spec
# must appear exactly once (checked by `--site`, which CI runs), so a new spec area can't silently drop out.
CAPABILITIES = [
    ("Application, settings and installation", ["UI", "SYS"]),
    ("Projects, structures and revisions", ["PRJ", "PDAT", "PRPC"]),
    ("Pages, printing and file exchange", ["PAGE"]),
    ("2D drawing and dimensioning", ["GED"]),
    ("Symbols, devices and device tags", ["DEV", "FUN", "PRPB"]),
    ("Schematic editing and cross-references", ["EDT"]),
    ("Symbol, form and title block libraries", ["MD"]),
    ("Connections, potentials and numbering", ["CON", "NUM"]),
    ("Cables, terminals and plugs", ["CAB", "TRM"]),
    ("PLC and I/O", ["PLC"]),
    ("Reusable circuits and variants", ["MAC"]),
    ("Parts management and data exchange", ["PART", "PRPA", "FDEF"]),
    ("Checks and reports", ["RPT"]),
    ("Translation and drawing standards", ["TRN"]),
    ("Automation, scripting and API", ["AUTO", "API"]),
    ("Refinements across areas", ["NEWS"]),
    ("Fluid power and single-line diagrams", ["FLU"]),
    ("Pre-planning and P&ID", ["PRE"]),
    ("3D panel layout, wiring and manufacturing", ["P3D", "RTE", "MFG"]),
    ("Wire harness design", ["HLIB", "HPRT", "HPRJ", "HWS", "HDOC"]),
    ("Rule-based project configuration", ["ECC", "ECM", "ECT", "ECF", "ECU", "ECS", "ECA"]),
    ("Collaboration and web viewing", ["CLD"]),
    ("Building automation and production data", ["BLD"]),
    ("AI agents building live through MCP", ["MCP"]),
]


def facts():
    """{name: count} of the codebase. Text counts, not a build: `#[test]` minus `#[ignore]` attributes matches the
    number of tests `cargo test` runs (ignored ones are performance measurements)."""
    tests = lines = 0
    for f in glob.glob(os.path.join(ROOT, "crates", "**", "*.rs"), recursive=True):
        text = open(f, encoding="utf8").read()
        tests += len(re.findall(r"^\s*#\[test\]", text, re.M)) - len(re.findall(r"^\s*#\[ignore\b", text, re.M))
        lines += text.count("\n")
    return {
        "tests": tests,
        "crates": len(glob.glob(os.path.join(ROOT, "crates", "*", "Cargo.toml"))),
        "decisions": len([f for f in os.listdir(os.path.join(ROOT, "docs", "adr")) if re.match(r"^\d{4}-.*\.md$", f)]),
        "rust_lines": lines,
    }


def toml_str(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def site(m):
    """data/progress/seized-schematic.toml for SeizedSoftware/seizedsoftware.com (see its docs/decisions/0004)."""
    ids, tags = m["ids"], m["tags"]
    untagged = [r for r in ids if tags[r] not in ("core", "ext", "later")]
    if untagged:
        sys.exit(f"untagged requirements can't be placed in a scope: {' '.join(untagged)}")
    mapped = [pre for _, pres in CAPABILITIES for pre in pres]
    missing = [pre for pre in m["prefixes"] if pre not in mapped]
    extra = [pre for pre in mapped if pre not in m["prefixes"]]
    twice = sorted({pre for pre in mapped if mapped.count(pre) > 1})
    if missing or extra or twice:
        sys.exit(f"CAPABILITIES must name every spec prefix once: missing {missing}, unknown {extra}, twice {twice}")
    head = subprocess.run(["git", "-C", ROOT, "log", "-1", "--format=%cs %h"], capture_output=True, text=True,
                          check=True).stdout.split()

    def block(name, ids):
        d, p, n = counts(m, ids)
        return [f"[{name}]", f"delivered = {d}", f"partial = {p}", f"total = {n}", ""]

    out = [
        "# Generated by `python3 tools/progress.py --site` in SeizedSoftware/seized-schematic",
        f"# at commit {head[1]}. Do not edit by hand: regenerate and replace the whole file.",
        "# Rules: docs/decisions/0004-product-progress.md.",
        "",
        'product = "Seized Schematic"',
        f"as_of = {head[0]}",
        "",
        *block("requirements", ids),
        *block("requirements.v1", [r for r in ids if tags[r] == "core"]),
        *block("requirements.extensions", [r for r in ids if tags[r] == "ext"]),
        *block("requirements.later", [r for r in ids if tags[r] == "later"]),
        "[facts]",
        *(f"{k} = {v}" for k, v in facts().items()),
        "",
    ]
    per_phase, road = m["per_phase"], m["roadmap"]
    for ph in sorted(set(per_phase) | set(road)):
        out += ["[[phase]]", f"number = {ph}", f"name = {toml_str(road[ph][0])}"]
        if ph in per_phase:
            out += [f"done = {per_phase[ph][0]}", f"tasks = {per_phase[ph][1]}"]
        else:
            out.append(f"roadmap_items = {road[ph][2]}")
        out.append("")
    for name, pres in CAPABILITIES:
        d, p, n = counts(m, [r for r in ids if r.split("-")[0] in pres])
        out += ["[[capability]]", f"name = {toml_str(name)}", f"delivered = {d}", f"partial = {p}", f"total = {n}", ""]
    return "\n".join(out).rstrip("\n") + "\n"


def replace_block(text, name, lines):
    """`text` with the lines between `<!-- name:start -->` and `<!-- name:end -->` replaced."""
    start, end = f"<!-- {name}:start -->", f"<!-- {name}:end -->"
    a, b = text.index(start) + len(start), text.index(end)
    return text[:a] + "\n" + "\n".join(lines) + "\n" + text[b:]


def main():
    m = measure()
    if "--site" in sys.argv[1:]:
        sys.stdout.write(site(m))
        return
    badge, summary, areas = markdown(m)
    if "--readme" in sys.argv[1:]:
        # Rewrites README.md's badge and its progress and area blocks in place.
        path = os.path.join(ROOT, "README.md")
        text = open(path, encoding="utf8").read()
        text = re.sub(r"badge/requirements-[^\"]*-blue", f"badge/requirements-{badge}-blue", text)
        # The date the numbers were measured at: the measured commit's, as the site's file says.
        day = subprocess.run(["git", "-C", ROOT, "log", "-1", "--format=%cs"], capture_output=True, text=True,
                             check=True).stdout.strip()
        text = re.sub(r"Status as of \d{4}-\d{2}-\d{2}", f"Status as of {day}", text)
        text = replace_block(text, "progress", summary)
        text = replace_block(text, "areas", areas)
        open(path, "w", encoding="utf8").write(text)
        return
    print(f"![Requirements](https://img.shields.io/badge/requirements-{badge}-blue)")
    print()
    print("\n".join(summary))
    print()
    if "--areas" in sys.argv[1:]:
        print("\n".join(areas))


if __name__ == "__main__":
    main()
