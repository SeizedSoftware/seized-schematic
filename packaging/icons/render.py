#!/usr/bin/env python3
"""Renders the application icon into the formats the packages need.

    python3 packaging/icons/render.py

Writes, beside the drawing `seized-schematic.svg`: `<size>.png` for Linux, `seized-schematic.ico`
for Windows and `seized-schematic.icns` for macOS. Needs `resvg` (`cargo install resvg`). The
results are committed, so that a build needs no renderer: run this after changing the drawing.
"""

import struct
import subprocess
from pathlib import Path

HERE = Path(__file__).parent
SVG = HERE / "seized-schematic.svg"
LINUX = (16, 32, 48, 64, 128, 256, 512)
WINDOWS = (16, 24, 32, 48, 64, 128, 256)
# The PNG types of an .icns container by pixel size (128 and up also serve as the @2x of half
# their size).
MACOS = {b"icp4": 16, b"icp5": 32, b"ic07": 128, b"ic08": 256, b"ic09": 512, b"ic10": 1024,
         b"ic11": 32, b"ic12": 64, b"ic13": 256, b"ic14": 512}


def png(size: int) -> bytes:
    out = HERE / f".{size}.tmp.png"
    subprocess.run(["resvg", "-w", str(size), "-h", str(size), str(SVG), str(out)], check=True)
    data = out.read_bytes()
    out.unlink()
    return data


def ico(images: dict[int, bytes]) -> bytes:
    head = struct.pack("<HHH", 0, 1, len(images))
    at = len(head) + 16 * len(images)
    entries = b""
    for size, data in images.items():
        edge = size % 256  # 0 stands for 256
        entries += struct.pack("<BBBBHHII", edge, edge, 0, 0, 1, 32, len(data), at)
        at += len(data)
    return head + entries + b"".join(images.values())


def icns(images: dict[bytes, bytes]) -> bytes:
    body = b"".join(kind + struct.pack(">I", len(data) + 8) + data for kind, data in images.items())
    return b"icns" + struct.pack(">I", len(body) + 8) + body


def main() -> None:
    sizes = {n: png(n) for n in sorted({*LINUX, *WINDOWS, *MACOS.values()})}
    for n in LINUX:
        (HERE / f"{n}.png").write_bytes(sizes[n])
    (HERE / "seized-schematic.ico").write_bytes(ico({n: sizes[n] for n in WINDOWS}))
    (HERE / "seized-schematic.icns").write_bytes(icns({k: sizes[n] for k, n in MACOS.items()}))


if __name__ == "__main__":
    main()
