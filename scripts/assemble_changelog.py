#!/usr/bin/env python3
"""Assemble the per-change files in ``changes/`` into ``CHANGELOG.md``.

Every pull request adds its own file under ``changes/`` instead of editing the
shared ``## [Unreleased]`` section of ``CHANGELOG.md``. Because each change
lives in its own file, two pull requests never touch the same lines, so they no
longer conflict and do not have to be merged one after another.

A fragment is a small Markdown file. Its body is one or more ``- `` bullets,
exactly as they should read in the changelog. A fragment may open with a single
``### Group`` line (for example ``### Security``); its bullets are then collected
under that heading, after the ungrouped ones, and fragments that share a heading
are merged under one copy of it.

Commands::

    assemble_changelog.py check               # validate every fragment (CI)
    assemble_changelog.py preview             # print the assembled block
    assemble_changelog.py release <version>   # write the section, delete fragments
        [--date YYYY-MM-DD] [--keep] [--allow-empty]

``release`` inserts a new ``## [X.Y.Z] - DATE`` section just below the empty
``## [Unreleased]`` heading (which is kept, empty, for the next cycle) and then
removes the fragment files, unless ``--keep`` is given.
"""
from __future__ import annotations

import argparse
import datetime as _dt
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CHANGES_DIR = ROOT / "changes"
CHANGELOG = ROOT / "CHANGELOG.md"
CONFLICT_MARKERS = ("<<<<<<<", "=======", ">>>>>>>")
GROUP_RE = re.compile(r"^###\s+(.+?)\s*$")
VERSION_RE = re.compile(r"^\d+\.\d+\.\d+$")


class FragmentError(ValueError):
    """A fragment file is malformed."""


def fragment_paths() -> list[Path]:
    """Every fragment in ``changes/``, in a stable order, README excluded."""
    if not CHANGES_DIR.is_dir():
        return []
    return sorted(
        p
        for p in CHANGES_DIR.glob("*.md")
        if p.name.lower() != "readme.md"
    )


def parse_fragment(path: Path) -> tuple[str | None, list[str]]:
    """Return ``(group, bullet_lines)`` for one fragment, validating it."""
    text = path.read_text(encoding="utf-8")
    for marker in CONFLICT_MARKERS:
        if marker in text:
            raise FragmentError(f"{path.name}: contains a merge conflict marker")
    lines = [line.rstrip() for line in text.splitlines()]
    # Drop leading and trailing blank lines.
    while lines and not lines[0].strip():
        lines.pop(0)
    while lines and not lines[-1].strip():
        lines.pop()
    if not lines:
        raise FragmentError(f"{path.name}: is empty")

    group: str | None = None
    match = GROUP_RE.match(lines[0])
    if match:
        group = match.group(1)
        lines = lines[1:]
        while lines and not lines[0].strip():
            lines.pop(0)
        if not lines:
            raise FragmentError(f"{path.name}: has a heading but no entries")

    if not lines[0].lstrip().startswith("-"):
        raise FragmentError(
            f"{path.name}: the first entry must be a '- ' bullet "
            f"(optionally after a single '### Group' line)"
        )
    for line in lines:
        if line.strip() and GROUP_RE.match(line):
            raise FragmentError(
                f"{path.name}: only one '### Group' line is allowed, at the top"
            )
    return group, lines


def collect(paths: list[Path]) -> list[str]:
    """Build the changelog body: ungrouped bullets first, then grouped ones."""
    ungrouped: list[str] = []
    grouped: dict[str, list[str]] = {}
    order: list[str] = []
    for path in paths:
        group, lines = parse_fragment(path)
        if group is None:
            ungrouped.extend(lines)
        else:
            if group not in grouped:
                grouped[group] = []
                order.append(group)
            grouped[group].extend(lines)

    body: list[str] = list(ungrouped)
    for group in order:
        if body:
            body.append("")
        body.append(f"### {group}")
        body.extend(grouped[group])
    return body


def normalise_version(value: str) -> str:
    version = value[1:] if value.startswith("v") else value
    if not VERSION_RE.match(version):
        raise SystemExit(f"error: version must be X.Y.Z (got {value!r})")
    return version


def cmd_check() -> int:
    problems = []
    for path in fragment_paths():
        try:
            parse_fragment(path)
        except FragmentError as exc:
            problems.append(str(exc))
    if problems:
        print("Invalid changelog fragments:", file=sys.stderr)
        for problem in problems:
            print(f"  - {problem}", file=sys.stderr)
        return 1
    print(f"OK: {len(fragment_paths())} changelog fragment(s) are well-formed.")
    return 0


def cmd_preview() -> int:
    body = collect(fragment_paths())
    if not body:
        print("(no changelog fragments)")
    else:
        print("\n".join(body))
    return 0


def cmd_release(version: str, date: str | None, keep: bool, allow_empty: bool) -> int:
    version = normalise_version(version)
    date = date or _dt.date.today().isoformat()
    if not re.match(r"^\d{4}-\d{2}-\d{2}$", date):
        raise SystemExit(f"error: --date must be YYYY-MM-DD (got {date!r})")

    paths = fragment_paths()
    body = collect(paths)
    if not body and not allow_empty:
        raise SystemExit(
            "error: no changelog fragments in changes/; nothing to release "
            "(pass --allow-empty to write an empty section)"
        )

    text = CHANGELOG.read_text(encoding="utf-8")
    if re.search(rf"^## \[{re.escape(version)}\]", text, re.M):
        raise SystemExit(f"error: ## [{version}] already exists in CHANGELOG.md")

    anchor = re.search(r"^## \[Unreleased\][^\n]*\n", text, re.M)
    if not anchor:
        raise SystemExit("error: CHANGELOG.md has no '## [Unreleased]' section")

    insert_at = anchor.end()
    # Skip the blank line(s) right after the Unreleased heading, so the new
    # section sits directly below it with exactly one blank line of separation.
    while insert_at < len(text) and text[insert_at] == "\n":
        insert_at += 1
    section = f"## [{version}] - {date}\n\n" + "\n".join(body) + "\n\n"
    updated = text[:insert_at] + section + text[insert_at:]
    CHANGELOG.write_text(updated, encoding="utf-8")

    if not keep:
        for path in paths:
            path.unlink()

    print(
        f"Wrote ## [{version}] - {date} with {len(paths)} fragment(s) "
        f"into CHANGELOG.md" + ("" if keep else " and removed the fragments.")
    )
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("check", help="validate every fragment")
    sub.add_parser("preview", help="print the assembled changelog block")
    release = sub.add_parser("release", help="write the section and remove fragments")
    release.add_argument("version", help="the release version, e.g. 0.12.17 or v0.12.17")
    release.add_argument("--date", help="release date YYYY-MM-DD (default: today, UTC)")
    release.add_argument("--keep", action="store_true", help="do not delete the fragments")
    release.add_argument(
        "--allow-empty", action="store_true", help="allow a release with no fragments"
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.command == "check":
        return cmd_check()
    if args.command == "preview":
        return cmd_preview()
    if args.command == "release":
        return cmd_release(args.version, args.date, args.keep, args.allow_empty)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
