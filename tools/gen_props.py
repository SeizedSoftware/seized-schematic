"""Generate crates/seized-core/props/catalog.toml from the property-model spec tables (T1.2).

Usage: python3 tools/gen_props.py            (run from the repository root)

Reads docs/spec/80-*.md, 81-*.md and 82-*.md, normalizes the per-section tables
(key | meaning | type | unit group | indexed | read-only) and writes one TOML catalog.
"""
import collections
import glob
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SPEC = os.path.join(ROOT, "docs", "spec")
OUT = os.path.join(ROOT, "crates", "seized-core", "props", "catalog.toml")

# Section id -> (class key, category) overrides; other sections use "Class: Category" titles.
OVERRIDES = {
    "PRPA-018": ("part_reference", None),
    "PRPA-019": ("part_reference", None),
    "PRPA-020": ("part_reference", None),
    "PRPA-021": ("part_reference_summary", "Summarized listings"),
    "PRPA-022": ("part_referenced", "Resolved data"),
    "PRPA-023": ("part", "Audit"),
    "PRPB-006": ("function", "Base"),
    "PRPB-036": ("reference", "Base"),
    "PRPB-037": ("text", "Base"),
    "PRPC-001": ("object", "Base"),
    "PRPC-017": ("form", "Base"),
}
PART_SECTIONS = {f"PRPA-{i:03d}" for i in range(1, 18)}

TYPES = {
    "text": "text",
    "text_ml": "ml_text", "ml_text": "ml_text", "multilingual text": "ml_text",
    "integer": "int", "decimal": "dec", "boolean": "bool",
    "quantity": "quantity", "value+unit": "quantity",
    "coordinate": "coord", "coordinate_1d": "coord", "coordinate_xy": "coord",
    "date_time": "datetime", "datetime": "datetime", "date/time": "datetime",
}

UNITS = {
    "length": "length", "area": "area", "volume": "volume", "mass": "mass", "power": "power",
    "work": "work", "work_torque": "work", "voltage": "voltage", "amperage": "current",
    "current": "current", "electrical_resistance": "resistance", "electrical resistance": "resistance",
    "electrical_capacity": "capacitance", "electrical capacity": "capacitance",
    "inductance": "inductance", "inductance_per_length": "inductance_per_length",
    "inductance per length": "inductance_per_length", "frequency": "frequency", "time": "time",
    "temperature": "temperature", "pressure": "pressure", "flow_rate": "flow_rate",
    "flow rate": "flow_rate", "standard_flow_rate": "standard_flow_rate",
    "standard flow rate": "standard_flow_rate", "mass_flow": "mass_flow", "mass flow": "mass_flow",
    "rated_speed": "rated_speed", "rated speed": "rated_speed", "speed": "speed",
    "dynamic_viscosity": "dynamic_viscosity", "dynamic viscosity": "dynamic_viscosity",
    "mass_per_volume": "mass_per_volume", "mass per volume": "mass_per_volume",
    "mass_per_length": "mass_per_length", "mass per length": "mass_per_length",
    "thermal_conductivity": "thermal_conductivity", "thermal conductivity": "thermal_conductivity",
    "inertia_moment": "inertia_moment", "inertia moment": "inertia_moment",
    "sound_pressure": "sound_pressure", "sound pressure": "sound_pressure",
    "emission": "emission", "percentage": "percentage", "relative_humidity": "relative_humidity",
    "relative humidity": "relative_humidity", "angle": "angle", "quantity": "count", "count": "count",
}


def snake(s):
    s = s.lower().replace("&", "and")
    s = re.sub(r"[^a-z0-9]+", "_", s).strip("_")
    return s


def class_of(sid, title):
    if sid in OVERRIDES:
        cls, cat = OVERRIDES[sid]
        return cls, cat or title.split(":", 1)[-1].strip()
    if sid in PART_SECTIONS:
        cat = re.sub(r"^(Part|Technical data:)\s*", "", title).strip()
        cat = cat[:1].upper() + cat[1:]
        return "part", cat or "General"
    if ":" in title:
        cls, cat = title.split(":", 1)
        return snake(cls), cat.strip()
    return snake(title), "General"


def slots(cell):
    c = cell.strip().lower()
    if c in ("-", "", "no"):
        return 0
    if "open" in c:
        return -1
    nums = [int(n) for n in re.findall(r"\d+", c)]
    return max(nums) if nums else 0


# Display names are derived from the key: the spec tables have no name column, and their
# "meaning" column is a description (81's "Type: …" prefix included), not a label.
# Words that a plain "underscores to spaces" pass gets wrong are spelled out here. The
# lists are taken from the tokens that occur in the catalog keys; extend them when a new
# spec table brings a new abbreviation (gen_props reports none of this, so look at the
# names it writes).

# Single tokens with a fixed spelling: acronyms, symbols, units, proper names.
WORDS = {
    **{w: w.upper() for w in (
        # engineering acronyms
        "ac", "dc", "dt", "id", "ip", "pe", "plc", "cpu", "led", "nc", "sh", "awg", "emc",
        "guid", "udt", "mac", "dhcp", "dns", "utc", "api", "dxf", "erp", "pdm", "sbom",
        "eib", "knx", "gmp", "hcs", "pcf", "tcf", "cra", "3d", "co2", "mb",
        # standards, approval and certification bodies
        "atex", "ccc", "ce", "csa", "din", "gb", "gost", "iec", "iso", "nfpa", "ul", "vde",
        "cn", "us", "ii",
        # functional safety (EN ISO 13849 / IEC 62061)
        "b10", "cl", "pl", "rdf", "sil", "mtbf", "mttf", "tmt1",
        "l35w10",
    )},
    "ids": "IDs", "mttfd": "MTTFd", "pfhd": "PFHd",
    # explosion-protection and breaking-capacity symbols
    "ca": "Ca", "ci": "Ci", "co": "Co", "la": "La", "li": "Li", "lo": "Lo", "ui": "Ui",
    "icm": "Icm", "ics": "Ics", "icu": "Icu",
    # units
    "hz": "Hz", "kw": "kW", "um": "µm", "10c": "10 °C", "20c": "20 °C",
    # protocol, product and data-model names
    "bacnet": "BACnet", "ethernet": "Ethernet", "siemens": "Siemens",
    "automationml": "AutomationML", "mastersystemid": "masterSystemID",
    "templateidentifier": "templateIdentifier", "pandi": "P&I",
    "pct": "PCT",  # process control technology; "per cent" is spelled out in PHRASES
    # abbreviations that take a full stop
    "incl": "incl.", "suppl": "suppl.",
}

# Token sequences rendered as one unit, matched longest first. Mostly units and symbols
# that the key spelled out letter by letter.
PHRASES = {
    "acc_to": "acc. to", "accord_with": "accord. with", "no_of": "no. of",
    "sheet_no": "sheet no.", "yes_no": "yes/no",
    "as_pct_of": "as % of", "in_pct_r_h": "in %r.H.",
    "k_w": "kW", "kg_m": "kg/m", "kg_1000_m": "kg/1000 m", "m3_h": "m³/h", "l_h": "l/h",
    "plus_20_c": "+20 °C", "35_35c": "35/35 °C",
    "d_x_h": "D x H", "i_o": "I/O", "i_pcf": "iPCF", "pcf_hcs": "PCF/HCS",
    "p_and_i": "P&I", "p_o_box": "P.O. box", "po_box": "PO box", "e_mail": "e-mail",
    "m_cad": "M-CAD", "knx_rf": "KNX-RF", "co2_eq": "CO2-eq", "n_th": "nth",
    "automation_ml": "AutomationML", "step_7": "STEP 7", "cos_phi": "cos phi",
    "pre_planning": "pre-planning",
    # The spec writes "(ln)" for the rated current; the symbol is In.
    "current_ln": "current In",
    # A spec-wide "dt" → "device tag" substitution split the "udt" of these keys.
    "udevice_tag": "UDT",
}
PHRASE_TOKENS = sorted((p.split("_") for p in PHRASES), key=len, reverse=True)


def humanize(key):
    """Display name for a property key: `part.dt_id` → "DT ID".

    Dotted keys carry a class prefix (`part.`, `part_ref.`, …) that the class already
    states, so only the part after the last dot is named.
    """
    toks = key.rsplit(".", 1)[-1].split("_")
    words = []
    i = 0
    while i < len(toks):
        for ph in PHRASE_TOKENS:
            if toks[i:i + len(ph)] == ph:
                words.append(PHRASES["_".join(ph)])
                i += len(ph)
                break
        else:
            t = toks[i]
            if t in WORDS:
                t = WORDS[t]
            # A lone letter is a variant, axis or slot name (variant A, X coordinate, slot
            # N); only "a" doubles as the article, and as such it never ends a key.
            elif len(t) == 1 and t.isalpha() and (t != "a" or i == len(toks) - 1):
                t = t.upper()
            words.append(t)
            i += 1
    s = " ".join(words)
    return s[:1].upper() + s[1:]


def main():
    props = []
    problems = []
    for f in sorted(glob.glob(os.path.join(SPEC, "8[0-2]-*.md"))):
        sid = title = None
        for line in open(f, encoding="utf8"):
            m = re.match(r"^### (PRP[ABC]-\d{3}) (.*?)\s*`\[", line)
            if m:
                sid, title = m.group(1), m.group(2).strip()
                continue
            if not (sid and line.startswith("| `")):
                continue
            cells = [c.strip() for c in line.strip().strip("|").split("|")]
            if len(cells) != 6:
                problems.append(f"{sid}: bad row {line.strip()[:60]}")
                continue
            key = cells[0].strip("`")
            ty = TYPES.get(cells[2].lower())
            if ty is None:
                problems.append(f"{sid}/{key}: unknown type {cells[2]!r}")
                continue
            unit = ""
            if ty == "quantity":
                unit = UNITS.get(cells[3].lower(), "")
                if not unit:
                    ty = "dec"  # quantity without a known unit group: plain number
            cls, cat = class_of(sid, title)
            props.append({
                "class": cls, "key": key, "name": humanize(key), "type": ty, "unit": unit,
                "slots": slots(cells[4]), "read_only": cells[5].lower() in ("computed", "yes"),
                "category": cat, "description": cells[1], "spec": sid,
            })
    # Disambiguate duplicate keys within a class.
    seen = collections.Counter()
    for p in props:
        seen[(p["class"], p["key"])] += 1
        if seen[(p["class"], p["key"])] > 1:
            p["key"] = f'{p["key"]}_{seen[(p["class"], p["key"])]}'
    os.makedirs(os.path.dirname(OUT), exist_ok=True)

    def q(s):
        return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'

    with open(OUT, "w", encoding="utf8") as o:
        o.write("# GENERATED by tools/gen_props.py from docs/spec/80-82 — do not edit by hand.\n\n")
        for p in props:
            o.write("[[prop]]\n")
            for k in ("class", "key", "name", "type", "unit", "category", "description", "spec"):
                o.write(f"{k} = {q(p[k])}\n")
            o.write(f'slots = {p["slots"]}\nread_only = {str(p["read_only"]).lower()}\n\n')
    classes = collections.Counter(p["class"] for p in props)
    print(f"{len(props)} properties in {len(classes)} classes -> {os.path.relpath(OUT, ROOT)}")
    for c, n in classes.most_common(12):
        print(f"  {n:5d} {c}")
    for pr in problems:
        print("PROBLEM", pr, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
