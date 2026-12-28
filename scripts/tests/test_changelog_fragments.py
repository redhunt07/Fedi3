#!/usr/bin/env python3
"""Exercise the changelog-fragment assembler and validate the committed fragments."""
import importlib.util
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
_spec = importlib.util.spec_from_file_location(
    "assemble_changelog", ROOT / "scripts" / "assemble_changelog.py"
)
asm = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(asm)


class ChangelogFragments(unittest.TestCase):
    def _write(self, directory: Path, name: str, text: str) -> Path:
        path = directory / name
        path.write_text(text, encoding="utf-8")
        return path

    def test_parse_plain_bullet(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = self._write(Path(tmp), "a.md", "- Did a thing.\n")
            self.assertEqual(asm.parse_fragment(path), (None, ["- Did a thing."]))

    def test_parse_group_and_strips_blank_lines(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = self._write(Path(tmp), "s.md", "\n### Security\n\n- Hardened X.\n\n")
            self.assertEqual(asm.parse_fragment(path), ("Security", ["- Hardened X."]))

    def test_empty_fragment_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = self._write(Path(tmp), "e.md", "\n\n")
            with self.assertRaises(asm.FragmentError):
                asm.parse_fragment(path)

    def test_conflict_marker_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = self._write(Path(tmp), "c.md", "- a\n<<<<<<< HEAD\n- b\n")
            with self.assertRaises(asm.FragmentError):
                asm.parse_fragment(path)

    def test_non_bullet_first_line_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = self._write(Path(tmp), "p.md", "Just prose, no bullet.\n")
            with self.assertRaises(asm.FragmentError):
                asm.parse_fragment(path)

    def test_collect_orders_ungrouped_then_grouped_and_merges_headings(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmpdir = Path(tmp)
            self._write(tmpdir, "01-feature.md", "- Feature one.")
            self._write(tmpdir, "02-fix.md", "- Fix two.")
            self._write(tmpdir, "03-sec.md", "### Security\n- Guard A.")
            self._write(tmpdir, "04-sec.md", "### Security\n- Guard B.")
            paths = sorted(tmpdir.glob("*.md"))
            body = asm.collect(paths)
            self.assertEqual(
                body,
                [
                    "- Feature one.",
                    "- Fix two.",
                    "",
                    "### Security",
                    "- Guard A.",
                    "- Guard B.",
                ],
            )

    def test_release_inserts_section_and_removes_fragments(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmpdir = Path(tmp)
            changes = tmpdir / "changes"
            changes.mkdir()
            self._write(changes, "a.md", "- Added a thing.")
            self._write(changes, "b.md", "### Security\n- Fixed a leak.")
            changelog = tmpdir / "CHANGELOG.md"
            changelog.write_text(
                "# Changelog\n\n## [Unreleased]\n\n## [0.1.0] - 2026-01-01\n\n- First.\n",
                encoding="utf-8",
            )
            orig = (asm.CHANGES_DIR, asm.CHANGELOG)
            asm.CHANGES_DIR, asm.CHANGELOG = changes, changelog
            try:
                rc = asm.cmd_release("0.2.0", date="2026-02-02", keep=False, allow_empty=False)
            finally:
                asm.CHANGES_DIR, asm.CHANGELOG = orig
            self.assertEqual(rc, 0)
            text = changelog.read_text(encoding="utf-8")
            self.assertIn("## [Unreleased]", text)
            self.assertIn("## [0.2.0] - 2026-02-02", text)
            self.assertIn("- Added a thing.", text)
            self.assertIn("### Security", text)
            # New section sits above the previous release, Unreleased stays empty.
            self.assertLess(text.index("## [0.2.0]"), text.index("## [0.1.0]"))
            self.assertLess(text.index("## [Unreleased]"), text.index("## [0.2.0]"))
            self.assertEqual(list(changes.glob("*.md")), [])

    def test_release_refuses_duplicate_version(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmpdir = Path(tmp)
            changes = tmpdir / "changes"
            changes.mkdir()
            self._write(changes, "a.md", "- Something.")
            changelog = tmpdir / "CHANGELOG.md"
            changelog.write_text(
                "# Changelog\n\n## [Unreleased]\n\n## [0.2.0] - 2026-02-02\n\n- Old.\n",
                encoding="utf-8",
            )
            orig = (asm.CHANGES_DIR, asm.CHANGELOG)
            asm.CHANGES_DIR, asm.CHANGELOG = changes, changelog
            try:
                with self.assertRaises(SystemExit):
                    asm.cmd_release("0.2.0", date="2026-02-02", keep=False, allow_empty=False)
            finally:
                asm.CHANGES_DIR, asm.CHANGELOG = orig

    def test_committed_fragments_are_valid(self):
        # Any fragment committed under changes/ must pass validation, so a broken
        # one fails CI instead of the next release.
        for path in asm.fragment_paths():
            with self.subTest(fragment=path.name):
                asm.parse_fragment(path)


if __name__ == "__main__":
    unittest.main()
