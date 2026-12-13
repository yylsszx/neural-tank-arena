#!/usr/bin/env python3
"""Subset Noto Serif SC (思源宋体) down to the glyphs the game actually uses.

The full font is ~10 MB per weight — far too heavy to embed in wasm. This
script scans every Rust source and the web shell for CJK characters, unions
that with printable ASCII, then emits tiny subset TTFs into assets/fonts
(for `include_bytes!` in the wasm) and a subset woff2 into web/assets/fonts
(for the boot screen's @font-face).

The classical look comes from the Song-style serif — 宋体之正，非书法之姿。
"""
from __future__ import annotations

import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "crates" / "game" / "src"
WEB = ROOT / "web"
FONTS = ROOT / "assets" / "fonts"
WEB_FONTS = WEB / "assets" / "fonts"
SRC_FONT_DIR = Path("/usr/share/fonts/truetype/noto-serif-sc")

WEIGHTS = {
    "SerifSC-Regular.ttf": "NotoSerifSC-Regular.ttf",
    "SerifSC-SemiBold.ttf": "NotoSerifSC-SemiBold.ttf",
    "SerifSC-Bold.ttf": "NotoSerifSC-Bold.ttf",
}

# Glyphs that must always ride along: ASCII, digits, and the punctuation
# the bilingual UI leans on (CJK + typographic middots/dashes).
BASE = set(chr(c) for c in range(0x20, 0x7F))
BASE |= set("·—…×÷°µ%‰")
BASE |= set("，。、：；？！「」『』（）《》〈〉【】～")


def is_cjk(ch: str) -> bool:
    o = ord(ch)
    return (
        0x2E80 <= o <= 0x9FFF  # CJK radicals..Yi
        or 0x3000 <= o <= 0x303F  # CJK punctuation
        or 0xFF00 <= o <= 0xFFEF  # fullwidth forms
        or 0x2000 <= o <= 0x206F  # general punctuation (—…)
    )


def collect() -> set[str]:
    chars = set(BASE)
    for rs in SRC.glob("**/*.rs"):
        chars |= {ch for ch in rs.read_text(encoding="utf-8") if is_cjk(ch)}
    for html in WEB.glob("*.html"):
        chars |= {ch for ch in html.read_text(encoding="utf-8") if is_cjk(ch)}
    return chars


def main() -> None:
    charset = collect()
    text = "".join(sorted(charset))
    print(f"charset: {len(charset)} glyphs ({text[:60]}...)")

    FONTS.mkdir(parents=True, exist_ok=True)
    WEB_FONTS.mkdir(parents=True, exist_ok=True)

    tmp = ROOT / "target" / "subset"
    tmp.mkdir(parents=True, exist_ok=True)
    textfile = tmp / "glyphs.txt"
    textfile.write_text(text, encoding="utf-8")

    for out_name, src_name in WEIGHTS.items():
        src = SRC_FONT_DIR / src_name
        if not src.exists():
            sys.exit(f"missing source font {src}")
        dst = FONTS / out_name
        cmd = [
            sys.executable, "-m", "fontTools.subset",
            str(src),
            f"--text-file={textfile}",
            f"--output-file={dst}",
            "--no-layout-closure",
            "--drop-tables+=DSIG",
            "--name-IDs=1,2,3,4,6",
            "--notdef-outline",
            "--recommended-glyphs",
        ]
        subprocess.run(cmd, check=True)
        size = dst.stat().st_size
        print(f"{out_name}: {size/1024:.0f} KB")

    # Boot-screen webfont: one woff2 (SemiBold) covering the same charset.
    src = SRC_FONT_DIR / "NotoSerifSC-SemiBold.ttf"
    web_dst = WEB_FONTS / "SerifSC-SemiBold.woff2"
    cmd = [
        sys.executable, "-m", "fontTools.subset",
        str(src),
        f"--text-file={textfile}",
        f"--output-file={web_dst}",
        "--flavor=woff2",
        "--no-layout-closure",
        "--drop-tables+=DSIG",
        "--name-IDs=1,2,3,4,6",
        "--notdef-outline",
        "--recommended-glyphs",
    ]
    subprocess.run(cmd, check=True)
    print(f"web woff2: {web_dst.stat().st_size/1024:.0f} KB")


if __name__ == "__main__":
    main()
