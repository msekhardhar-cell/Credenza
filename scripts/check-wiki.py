#!/usr/bin/env python3
"""Checks wiki/, which GitHub shows as the wiki: that links lead to a page and a heading that are there, that pictures
are there and used, that the sidebar has every page, and that no word is only for developers."""

import re
import sys
from pathlib import Path
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parent.parent
WIKI = ROOT / "wiki"
OF_THE_WIKI = "https://github.com/zen8labs/Credenza/wiki"
LINK = re.compile(r"(!?)\[(?:[^\[\]]|\[[^\]]*\])*\]\(([^)\s]+)\)")
SPECIAL = {"_Sidebar", "_Footer"}
# What the code calls things, and users never see.
OF_THE_CODE = re.compile(r"\bHub\b|ADR-\d|\.\./|crates/hub-(?!core/src/system\.rs)")


def text_of(path):
    """The page without what is in code blocks, where nothing is a link or a heading."""
    return re.sub(r"^( *)```.*?^\1```", "", path.read_text(), flags=re.M | re.S)


def anchors(text):
    """What GitHub makes of the headings."""
    found = set()
    for heading in re.findall(r"^#{1,6} (.+)$", text, flags=re.M):
        heading = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading).strip().lower()
        anchor = base = re.sub(r"[^\w\- ]", "", heading).replace(" ", "-")
        count = 0
        while anchor in found:
            count += 1
            anchor = f"{base}-{count}"
        found.add(anchor)
    return found


def main():
    pages = {path.stem: text_of(path) for path in sorted(WIKI.glob("*.md"))}
    headings = {name: anchors(text) for name, text in pages.items()}
    images = {f"images/{path.name}" for path in (WIKI / "images").iterdir()}
    faults, used = [], set()

    def check(where, page, target):
        name, _, anchor = target.partition("#")
        name = name or page
        if name not in pages or name in SPECIAL:
            faults.append(f"{where}: there is no page {name!r}")
        elif anchor and unquote(anchor) not in headings[name]:
            faults.append(f"{where}: {name} has no heading #{anchor}")

    for name, text in pages.items():
        where = f"wiki/{name}.md"
        for is_image, target in LINK.findall(text):
            if is_image:
                used.add(target)
                if target not in images:
                    faults.append(f"{where}: there is no picture {target!r}")
            elif "://" not in target:
                check(where, name, target)
        for word in OF_THE_CODE.finditer((WIKI / f"{name}.md").read_text()):
            faults.append(f"{where}: {word[0]!r} is for developers")

    listed = {target for _, target in LINK.findall(pages["_Sidebar"])}
    for name in pages.keys() - SPECIAL - listed:
        faults.append(f"wiki/_Sidebar.md: {name} is missing")

    # What leads there from elsewhere, and uses its pictures.
    for path in [ROOT / "README.md", ROOT / "README_vi.md", ROOT / "crates/hub-pipe/README.md"]:
        text = path.read_text()
        for target in re.findall(re.escape(OF_THE_WIKI) + r"/([^)\s]+)", text):
            check(path.relative_to(ROOT), "", target)
        for image in re.findall(r"\./wiki/(images/[^\"')\s]+)", text):
            used.add(image)
            if image not in images:
                faults.append(f"{path.relative_to(ROOT)}: there is no picture {image!r}")
    faults += [f"wiki/{image} is not used" for image in images - used]

    print("\n".join(sorted(faults)) or f"{len(pages)} pages are fine")
    return bool(faults)


if __name__ == "__main__":
    sys.exit(main())
