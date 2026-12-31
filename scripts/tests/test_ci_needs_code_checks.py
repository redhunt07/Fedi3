#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
# SPDX-License-Identifier: AGPL-3.0-only

import sys
import unittest
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

from ci_needs_code_checks import needs_code_checks  # noqa: E402


class NeedsCodeChecksTest(unittest.TestCase):
    def test_an_announcement_does_not(self):
        self.assertFalse(needs_code_checks([
            "ANNOUNCEMENTS.md", "ANNOUNCEMENTS.it.md", "docs/app_guide.md",
            "docs/it/app_guide.md", "docs/releases/v1.0.3.md",
            "site/build.mjs", "site/lib/render.mjs", "changes/a.md",
        ]))

    def test_code_does_even_with_documents(self):
        for path in ("app/lib/main.dart", "crates/fedi3_core/src/ap.rs",
                     "Cargo.lock", "docs/assets/header.svg",
                     "relays/relays.json", ".github/workflows/ci.yml",
                     "app/third_party/x/README.md", "something/new.txt"):
            self.assertTrue(needs_code_checks(["README.md", path]), path)

    def test_an_unknown_change_does(self):
        self.assertTrue(needs_code_checks([]))

    def test_the_long_jobs_ask_and_a_release_runs_them_all(self):
        jobs = yaml.safe_load(
            (ROOT / ".github/workflows/ci.yml").read_text())["jobs"]
        for name in ("rust", "postgres", "flutter", "windows-video"):
            self.assertEqual(jobs[name]["needs"], ["changes"])
            self.assertEqual(jobs[name]["if"],
                             "needs.changes.outputs.code == 'true'")
        # What checks the documents themselves always runs.
        self.assertNotIn("if", jobs["operations"])
        steps = jobs["changes"]["steps"]
        self.assertIn("refs/heads/main", steps[-1]["run"])


if __name__ == "__main__":
    unittest.main()
