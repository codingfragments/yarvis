#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""
Build daily-dashboard.skill (Claude Desktop direct import) and daily-dashboard.zip
(Claude Code / Cowork unzip bundle) for Dashboard v2 (`yarvis mcp`).

Usage:
    build_skill.py [output_dir]

Default output:
    ./dist/daily-dashboard.skill
    ./dist/daily-dashboard.zip

Both archives contain a single top-level directory `daily-dashboard/`:
    daily-dashboard/
        SKILL.md   (copied from daily-dashboard-SKILL.md)

All schema docs and validation now live inside `yarvis mcp` (`yarvis://docs/*`).
`briefing_config.yaml` is intentionally NOT packaged — it stays local to the user.
"""
from __future__ import annotations

import re
import shutil
import sys
import zipfile
from pathlib import Path

SKILL_NAME = "daily-dashboard"
HERE = Path(__file__).resolve().parent

BUNDLE_FILES: dict[str, str] = {
    "daily-dashboard-SKILL.md": "SKILL.md",
}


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


def main() -> None:
    out_dir = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else HERE / "dist"
    out_dir.mkdir(parents=True, exist_ok=True)
    skill_path = out_dir / f"{SKILL_NAME}.skill"
    zip_path = out_dir / f"{SKILL_NAME}.zip"

    missing = [src for src in BUNDLE_FILES if not (HERE / src).is_file()]
    if missing:
        print(f"ERROR: missing source files in {HERE}: {missing}", file=sys.stderr)
        sys.exit(1)

    fm = read_frontmatter(HERE / "daily-dashboard-SKILL.md")
    if fm.get("name") != SKILL_NAME or not fm.get("version"):
        print(
            f"ERROR: invalid SKILL.md frontmatter (name={fm.get('name')!r}, version={fm.get('version')!r})",
            file=sys.stderr,
        )
        sys.exit(1)

    with zipfile.ZipFile(skill_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        for src_name, dst_name in BUNDLE_FILES.items():
            src_path = HERE / src_name
            arcname = f"{SKILL_NAME}/{dst_name}"
            zf.write(src_path, arcname=arcname)

    shutil.copyfile(skill_path, zip_path)

    size = skill_path.stat().st_size
    print(f"Built {skill_path} ({SKILL_NAME} v{fm['version']}, {size} bytes)")
    print(f"Built {zip_path} ({SKILL_NAME} v{fm['version']}, {size} bytes)")


if __name__ == "__main__":
    main()
