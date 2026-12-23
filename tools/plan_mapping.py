"""The task tables and the "Requirement mapping" block of a phase plan, shared by tools/check_plan.py and
tools/progress.py.

The block is a fenced code block after the heading "## Requirement mapping". Each entry names a destination, a
colon, then requirement ids: `T3.5: DEV-022 GED-014~` (a task) or `Phase 5 (what moves there): FUN-019 EDT-036~`
(a later phase). `A-001..005` is a range; a trailing `~` marks the remaining part of a requirement that another
destination owns.
"""
import re

TOKEN = re.compile(r"([A-Z][A-Z0-9]{1,5})-(\d{3})(?:\.\.(\d{3}))?(~?)")
# An entry starts with a task (`T4.1:`) or a phase (`Phase 5 (`, `Phase 0–1 (`); any other line continues the
# previous entry, because a phase's description may wrap over several lines.
ENTRY = re.compile(r"(T\d+\.\d+|Phase \d+)\b")


def entries(text):
    """The mapping block's entries, wrapped lines joined."""
    block = re.search(r"## Requirement mapping.*?```\n(.*?)```", text, re.S).group(1)
    out = []
    for line in block.splitlines():
        if ENTRY.match(line) or not out:
            out.append(line)
        else:
            out[-1] += " " + line
    return out


def split(entry):
    """(destination, ids) at the first colon outside parentheses: descriptions contain colons of their own."""
    depth = 0
    for i, ch in enumerate(entry):
        depth += (ch == "(") - (ch == ")")
        if ch == ":" and depth == 0:
            return entry[:i].strip(), entry[i + 1 :]
    return None


def mapping(path):
    """(destination, requirement id, is remainder) for every id in a plan's mapping block."""
    for entry in entries(open(path, encoding="utf8").read()):
        parts = split(entry)
        if parts is None:
            continue
        dest, refs = parts
        for tok in refs.split():
            m = TOKEN.fullmatch(tok)
            if not m:
                continue
            hi = int(m.group(3) or m.group(2))
            for k in range(int(m.group(2)), hi + 1):
                yield dest, f"{m.group(1)}-{k:03d}", bool(m.group(4))


def tasks(path):
    """{task id: done} from a plan's task tables."""
    out = {}
    for line in open(path, encoding="utf8"):
        m = re.match(r"^\| \[([ x])\] (T\d+\.\d+) \|", line)
        if m:
            out[m.group(2)] = m.group(1) == "x"
    return out
