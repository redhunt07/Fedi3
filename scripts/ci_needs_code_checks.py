#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
# SPDX-License-Identifier: AGPL-3.0-only
"""Says whether a change needs the checks of the code.

Reads the changed files from the standard input, one per line, and prints
``true`` or ``false``. Only texts and the public site are left out, so a file
this script does not know always gets the whole set of checks.
"""

import sys


def is_document(path: str) -> bool:
    # The relay carries these pictures inside its program.
    if path.startswith("docs/assets/"):
        return False
    if path.startswith(("docs/", "site/", "changes/")):
        return True
    return path.endswith(".md") and "/" not in path


def needs_code_checks(paths: list[str]) -> bool:
    return not paths or not all(is_document(path) for path in paths)


if __name__ == "__main__":
    changed = [line.strip() for line in sys.stdin if line.strip()]
    print("true" if needs_code_checks(changed) else "false")
