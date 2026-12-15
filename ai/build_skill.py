#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""
Build Claude Desktop (.skill) and Claude Code / Cowork (.zip) skill bundles
for all Yarvis skills (`daily-dashboard` and `ask-tracker`).

Usage:
    build_skill.py [output_dir]

Default output:
    ./dist/daily-dashboard.skill   & ./dist/daily-dashboard.zip
    ./dist/ask-tracker.skill       & ./dist/ask-tracker.zip
"""
from __future__ import annotations

import re
import shutil
import sys
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent

SKILLS: list[tuple[str, str]] = [
    ("daily-dashboard", "daily-dashboard-SKILL.md"),
    ("ask-tracker", "ask-tracker-SKILL.md"),
]


def read_frontmatter(path: Path) -> dict[str, str]:
    text = path.read_text(encoding="utf-8")
    if not text.startswith("---\n"):
        return {}
    end = text.find("\n---\n", 4)
    if end == -1:
        return {}
    out: dict[str, str] = {}
    for line in text[4:end].splitlines():
        m = re.match(r"^([A-Za-z0-9_-]+):\s*(.*?)\s*$", line)
        if m:
            value = m.group(2)
            if len(value) >= 2 and value[0] == value[-1] and value[0] in ('"', "'"):
                value = value[1:-1]
            out[m.group(1)] = value
    return out


def build_one(out_dir: Path, skill_name: str, src_filename: str) -> None:
    src_path = HERE / src_filename
    if not src_path.is_file():
        print(f"ERROR: missing source file {src_path}", file=sys.stderr)
        sys.exit(1)

    fm = read_frontmatter(src_path)
    if fm.get("name") != skill_name or not fm.get("version"):
        print(
            f"ERROR: invalid frontmatter in {src_filename} (name={fm.get('name')!r}, version={fm.get('version')!r})",
            file=sys.stderr,
        )
        sys.exit(1)

    desc = fm.get("description", "")
    if len(desc) > 1024:
        print(
            f"ERROR: description in {src_filename} is {len(desc)} chars (Claude Desktop max is 1024)",
            file=sys.stderr,
        )
        sys.exit(1)

    skill_path = out_dir / f"{skill_name}.skill"
    zip_path = out_dir / f"{skill_name}.zip"

    with zipfile.ZipFile(skill_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.write(src_path, arcname=f"{skill_name}/SKILL.md")

    shutil.copyfile(skill_path, zip_path)

    size = skill_path.stat().st_size
    print(f"Built {skill_path} ({skill_name} v{fm['version']}, {size} bytes)")
    print(f"Built {zip_path} ({skill_name} v{fm['version']}, {size} bytes)")


def main() -> None:
    out_dir = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else HERE / "dist"
    out_dir.mkdir(parents=True, exist_ok=True)
    for skill_name, src_filename in SKILLS:
        build_one(out_dir, skill_name, src_filename)


if __name__ == "__main__":
    main()
