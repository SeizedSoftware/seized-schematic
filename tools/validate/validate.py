#!/usr/bin/env python3
"""Opens the files the program writes with other programs (T14.34, ADR-0313).

    SEIZED_EXPORTS=<folder> cargo test -p seized-schematic --lib exchange_files_of -- --ignored
    tools/validate/validate.py <folder> [kind ...]

Each check gets every file of its kind and yields what is wrong with it. A kind without any
file fails too: then the export wrote nothing. Without kinds all of them run.
"""

import csv
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree import ElementTree

HERE = Path(__file__).resolve().parent
CAEX = HERE.parents[1] / "crates/seized-io/tests/caex/CAEX_ClassModel_V2.15.xsd"
VERAPDF = "verapdf/cli:v1.30.4"

# The pilot cabinet's enclosure, mm: every 3D format has to give it back in its own unit.
ENCLOSURE_HEIGHT = 1000.0


def run(*command, **options):
    return subprocess.run(
        [str(c) for c in command], capture_output=True, text=True, errors="replace", **options
    )


def of(root, pattern):
    return sorted(root.rglob(pattern))


def listed(check, file):
    return list(check(file))


def each(check, files):
    """`check` for each of `files` side by side; what it finds, with the file."""
    with ProcessPoolExecutor() as pool:
        for file, problems in zip(files, pool.map(listed, [check] * len(files), files)):
            for problem in problems:
                yield file, problem


# PDF


def pdfa(root):
    """veraPDF: the archive files are PDF/A-1b."""
    files = of(root, "*-archive*.pdf")
    if not files:
        return files, []
    inside = [f"/data/{f.relative_to(root)}" for f in files]
    out = run(
        "docker", "run", "--rm", "--network", "none", "-v", f"{root}:/data:ro", VERAPDF,
        "--format", "json", "--flavour", "1b", *inside,
    )  # fmt: skip
    try:
        jobs = json.loads(out.stdout)["report"]["jobs"]
    except (ValueError, KeyError):
        return files, [(root, f"veraPDF: {out.stderr.strip()[-2000:]}")]
    problems = []
    for job in jobs:
        name = job["itemDetails"]["name"]
        results = job.get("validationResult") or []
        if not results:
            problems.append((name, "not read as a PDF"))
        for result in results:
            for rule in result["details"]["ruleSummaries"]:
                problems.append((name, f"{rule['clause']}: {rule['description']}"))
    if len(jobs) != len(files):
        problems.append((root, f"veraPDF read {len(jobs)} of {len(files)} files"))
    return files, problems


def check_pdf(file):
    out = run("qpdf", "--check", file)
    if out.returncode:
        yield (out.stdout + out.stderr).strip()[-1000:]
    if file.stem.endswith("-web") and "File is linearized" not in out.stdout:
        yield "not laid out for quick web display"
    if file.stem.endswith("-read-only"):
        if "modify other: not allowed" not in run("qpdf", "--show-encryption", file).stdout:
            yield "may be changed"
    if not run("pdftotext", file, "-").stdout.strip():
        yield "no text to search for"


def pdf(root):
    """qpdf: every PDF is sound, linearized or protected as asked; Poppler: it has text."""
    files = of(root, "*.pdf")
    return files, each(check_pdf, files)


# DXF


def dxf_texts(drawing):
    """Every text the drawing shows, in the blocks it uses too."""
    from ezdxf.lldxf.encoding import decode_dxf_unicode
    texts = Counter()
    todo = list(drawing.modelspace())
    while todo:
        e = todo.pop()
        kind = e.dxftype()
        if kind == "INSERT":
            todo += e.block()
            texts.update(a.dxf.text.strip() for a in e.attribs if not a.is_invisible)
        elif kind == "MTEXT":
            texts.update(line.strip() for line in e.plain_text(split=True))
        elif kind == "TEXT":
            texts[e.dxf.text.strip()] += 1
    del texts[""]
    # Up to R2004 a character outside the code page is written as \\U+xxxx.
    return Counter({decode_dxf_unicode(text): n for text, n in texts.items()})


def check_dxf(file):
    import ezdxf

    try:
        drawing = ezdxf.readfile(file)  # The strict reader: nothing is repaired.
    except (OSError, ezdxf.DXFError) as e:
        return [f"not read: {e}"], None
    audit = drawing.audit()
    problems = [f"{e.code}: {e.message}" for e in audit.errors + audit.fixes]
    if not len(drawing.modelspace()):
        problems.append("empty")
    if drawing.units != ezdxf.units.MM and drawing.dxfversion > "AC1009":
        problems.append(f"unit {drawing.units}, not mm")
    for picture in drawing.modelspace().query("IMAGE"):
        name = picture.image_def and picture.image_def.dxf.filename
        if not name or not (file.parent / name).is_file():
            problems.append(f"a picture without its file: {name}")
    return problems, dxf_texts(drawing)


def dxf(root):
    """ezdxf: every drawing reads without a repair, with the same texts in every version."""
    files = of(root, "*.dxf")
    problems = []
    texts = {}
    with ProcessPoolExecutor() as pool:
        for file, (found, shown) in zip(files, pool.map(check_dxf, files, chunksize=8)):
            problems += [(file, p) for p in found]
            parts = file.relative_to(root).parts
            if shown is None or "dxf" not in parts:
                continue
            version, kind = parts[parts.index("dxf") + 1].split("-")
            page = (parts[0], kind, file.name)
            first = texts.setdefault(page, (version, shown))
            if shown != first[1]:
                odd = list(((shown - first[1]) + (first[1] - shown)).items())[:5]
                problems.append((file, f"texts differ from {first[0]}: {odd}"))
    return files, problems


# 3D


def check_step(file):
    from OCP.Bnd import Bnd_Box
    from OCP.BRepBndLib import BRepBndLib
    from OCP.BRepCheck import BRepCheck_Analyzer
    from OCP.BRepGProp import BRepGProp
    from OCP.GProp import GProp_GProps
    from OCP.IFSelect import IFSelect_ReturnStatus
    from OCP.STEPControl import STEPControl_Reader
    from OCP.TopAbs import TopAbs_ShapeEnum
    from OCP.TopExp import TopExp_Explorer

    reader = STEPControl_Reader()
    if reader.ReadFile(str(file)) != IFSelect_ReturnStatus.IFSelect_RetDone:
        return ["not read"]
    reader.TransferRoots()
    shape = reader.OneShape()
    if shape.IsNull():
        return ["nothing in it"]
    problems = []
    if not BRepCheck_Analyzer(shape).IsValid():
        problems.append("not a valid shape")
    solids = TopExp_Explorer(shape, TopAbs_ShapeEnum.TopAbs_SOLID)
    count = hollow = 0
    while solids.More():
        count += 1
        volume = GProp_GProps()
        BRepGProp.VolumeProperties_s(solids.Current(), volume)
        hollow += volume.Mass() <= 0
        solids.Next()
    if not count:
        problems.append("no solids")
    if hollow:
        problems.append(f"{hollow} of {count} solids are inside out or empty")
    if file.parent.name == "3d":
        box = Bnd_Box()
        BRepBndLib.AddOptimal_s(shape, box, False, False)
        problems += check_height(box.CornerMax().Z() - box.CornerMin().Z())
    return problems


def check_height(height):
    if not ENCLOSURE_HEIGHT <= height < 1.5 * ENCLOSURE_HEIGHT:
        yield f"{height:g} mm high, not about {ENCLOSURE_HEIGHT:g}"


def step(root):
    """Open CASCADE: every STEP file gives valid solids of the right size."""
    files = of(root, "*.stp")
    return files, each(check_step, files)


def check_ifc(file):
    import ifcopenshell
    import ifcopenshell.geom
    import ifcopenshell.util.shape
    import ifcopenshell.validate

    log = ifcopenshell.validate.json_logger()
    ifcopenshell.validate.validate(str(file), log, express_rules=True)
    problems = [str(s["message"]) for s in log.statements]
    model = ifcopenshell.open(file)
    settings = ifcopenshell.geom.settings()
    settings.set("use-world-coords", True)
    heights = []
    for product in model.by_type("IfcElement"):
        if not product.Representation:
            continue
        shape = ifcopenshell.geom.create_shape(settings, product)
        z = shape.geometry.verts[2::3]
        heights += [min(z), max(z)]
    if not heights:
        return [*problems, "no shapes"]
    # IfcOpenShell gives metres whatever the unit of the file.
    return [*problems, *check_height(1000 * (max(heights) - min(heights)))]


def ifc(root):
    """IfcOpenShell: the schema and its rules hold, and the shapes have the right size."""
    files = of(root, "*.ifc")
    return files, each(check_ifc, files)


def check_gltf(file):
    out = run("node", HERE / "gltf.mjs", file)
    if out.returncode:
        return [f"the validator failed: {out.stderr.strip()[-1000:]}"]
    report = json.loads(out.stdout)
    problems = [f"{m['code']} {m['pointer']}: {m['message']}" for m in report["issues"]["messages"]]
    # glTF is in metres with y up.
    low, high = report["bounds"]
    return [*problems, *check_height(1000 * (high[1] - low[1]))]


def gltf(root):
    """The Khronos validator: no errors, warnings or hints, and the right size."""
    files = of(root, "*.gltf")
    return files, each(check_gltf, files)


def check_vrml(file):
    from vtkmodules.vtkIOImport import vtkVRMLImporter

    importer = vtkVRMLImporter()
    importer.SetFileName(str(file))
    importer.Update()
    renderer = importer.GetRenderer()
    if not renderer.GetActors().GetNumberOfItems():
        return ["nothing in it"]
    # VRML is in metres with y up.
    bounds = renderer.ComputeVisiblePropBounds()
    return list(check_height(1000 * (bounds[3] - bounds[2])))


def vrml(root):
    """VTK: every VRML file reads with the right size."""
    files = of(root, "*.wrl")
    return files, each(check_vrml, files)


# XML, workbooks and images


def check_aml(file):
    out = run("xmllint", "--noout", "--nonet", "--schema", CAEX, file)
    return out.stderr.strip().splitlines()[:5] if out.returncode else []


def aml(root):
    """xmllint: every AutomationML file fits the published CAEX schema."""
    files = of(root, "*.aml")
    return files, each(check_aml, files)


def cell(value):
    if value is None:
        return ""
    if isinstance(value, float) and value.is_integer():
        value = int(value)
    return str(value).replace("\r\n", "\n")


def trimmed(rows):
    rows = [list(r) for r in rows]
    for r in rows:
        while r and not r[-1]:
            r.pop()
    while rows and not rows[-1]:
        rows.pop()
    return rows


def workbook(root):
    """LibreOffice and openpyxl: every workbook opens in both, with the same cells."""
    import openpyxl

    files = of(root, "*.xlsx")
    problems = []
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        # Names of their own: LibreOffice writes them all into one folder.
        for n, file in enumerate(files):
            shutil.copy(file, tmp / f"{n}.xlsx")
        # Every sheet as a CSV file of its own, UTF-8, the cells as they are stored.
        csv_filter = "csv:Text - txt - csv (StarCalc):44,34,76,1,,0,false,false,false,false,false,-1"
        books = [tmp / f"{n}.xlsx" for n in range(len(files))]
        run(
            "soffice", f"-env:UserInstallation=file://{tmp}/profile", "--headless",
            "--convert-to", csv_filter, "--outdir", tmp / "csv", *books,
        )  # fmt: skip
        for n, file in enumerate(files):
            book = openpyxl.load_workbook(file)
            for sheet in book:
                name = tmp / "csv" / f"{n}-{sheet.title}.csv"
                if not name.exists():
                    problems.append((file, f"LibreOffice does not show the sheet {sheet.title}"))
                    continue
                with name.open(encoding="utf-8", newline="") as text:
                    shown = trimmed([c.replace("\r\n", "\n") for c in r] for r in csv.reader(text))
                stored = trimmed([cell(c) for c in r] for r in sheet.iter_rows(values_only=True))
                if not stored:
                    problems.append((file, f"the sheet {sheet.title} is empty"))
                for r, (a, b) in enumerate(zip(stored, shown), 1):
                    if a != b:
                        problems.append((file, f"{sheet.title}, row {r}: {a} shows as {b}"))
                        break
                if len(stored) != len(shown):
                    problems.append((file, f"{sheet.title}: {len(shown)} of {len(stored)} rows"))
    return files, problems


def check_image(file):
    out = run("identify", "-regard-warnings", "-format", "%m %w %h\n", file)
    # libtiff knows the predictor of a compressed picture only; ours says "none" in others too.
    said = [s for s in out.stderr.splitlines() if "Unknown field with tag 317 " not in s]
    if said or not out.stdout:
        return ["; ".join(said)[-500:] or "not read"]
    kind, width, height = out.stdout.split()[:3]
    wanted = {"JPG": "JPEG", "TIF": "TIFF"}.get(file.parents[1].name, file.parents[1].name)
    if not kind.startswith(wanted) or int(width) < 100 or int(height) < 100:
        return [f"{kind}, {width} x {height}"]
    return []


def image(root):
    """ImageMagick: every page image reads in the format asked for."""
    files = [f for f in of(root, "image/*/*/*") if f.is_file()]
    return files, each(check_image, files)


def check_svg(file):
    with tempfile.TemporaryDirectory() as tmp:
        out = run("rsvg-convert", "--width", "400", "-o", Path(tmp) / "page.png", file)
    if out.returncode or out.stderr.strip():
        return [out.stderr.strip()[-500:]]
    root = ElementTree.parse(file).getroot()
    if root.tag != "{http://www.w3.org/2000/svg}svg":
        return [f"starts with {root.tag}"]
    return []


def svg(root):
    """librsvg: every page of the web viewer draws."""
    files = of(root, "*.svg")
    return files, each(check_svg, files)


CHECKS = [pdfa, pdf, dxf, step, ifc, gltf, vrml, aml, workbook, image, svg]


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    root = Path(sys.argv[1]).resolve()
    asked = set(sys.argv[2:])
    unknown = asked - {c.__name__ for c in CHECKS}
    if unknown:
        sys.exit(f"No check is named {', '.join(sorted(unknown))}")
    bad = False
    for check in CHECKS:
        if asked and check.__name__ not in asked:
            continue
        files, problems = check(root)
        problems = list(problems)
        if not files:
            problems = [(root, "the export wrote no such file")]
        bad = bad or bool(problems)
        summary = re.sub(r"\s+", " ", check.__doc__)
        print(f"{'FAIL' if problems else 'ok':4} {check.__name__:8} {len(files):4} files  {summary}")
        for file, problem in problems[:40]:
            name = os.path.relpath(file, root) if Path(file).is_absolute() else file
            print(f"     {name}: {problem}")
        if len(problems) > 40:
            print(f"     and {len(problems) - 40} more")
        sys.stdout.flush()
    sys.exit(bad)


if __name__ == "__main__":
    main()
