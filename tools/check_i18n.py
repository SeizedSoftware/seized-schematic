"""Check the translation files crates/seized-schematic/i18n/<language>/*.toml.

Usage: python3 tools/check_i18n.py

Git puts a key that two branches added into a file twice, without a conflict, and the program then cannot read the file.
This names both lines. A key may be in two files of a language when both translate it alike, so that two branches can
bring the same text; it fails when they differ.
"""
import glob
import os
import sys
import tomllib

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")

errors = []
first = {}  # (language, key): (translation, place)
for path in sorted(glob.glob(os.path.join(ROOT, "crates", "seized-schematic", "i18n", "*", "*.toml"))):
    language, file = path.split(os.sep)[-2:]
    in_file = {}
    for n, line in enumerate(open(path, encoding="utf8"), 1):
        if not line.strip() or line.startswith("#"):
            continue
        # One entry a line, so that each has a place to name.
        try:
            ((key, text),) = tomllib.loads(line).items()
        except (tomllib.TOMLDecodeError, ValueError) as e:
            errors.append(f"{language}/{file}:{n} is not one `\"English\" = \"translation\"`: {e}")
            continue
        place = f"{language}/{file}:{n}"
        if key in in_file:
            errors.append(f"{place} {key!r} is already in line {in_file[key]}")
            continue
        in_file[key] = n
        other, where = first.setdefault((language, key), (text, place))
        if other != text:
            errors.append(f"{place} {key!r} is {text!r}, but {other!r} in {where}")
if not first:
    errors.append("no translations found")
for e in errors:
    print(e)
print(f"translations: {len(first)}  errors: {len(errors)}")
sys.exit(1 if errors else 0)
