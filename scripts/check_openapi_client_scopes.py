#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
# SPDX-License-Identifier: AGPL-3.0-only
"""Check that docs/openapi.yaml marks exactly the client-token routes of the core.

The allowlist lives in crates/fedi3_core/src/client_auth.rs (`client_route`). Every
operation it accepts must carry `x-fedi3-client-scope` with the matching scope, and no
other core operation may carry it. `--fix` inserts the missing markers.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = (ROOT / "crates/fedi3_core/src/client_auth.rs").read_text()
SPEC = ROOT / "docs/openapi.yaml"


def const_list(name):
    m = re.search(rf"const {name}: &\[&str\] = &\[(.*?)\];", SRC, re.S)
    return re.findall(r'"([^"]+)"', m.group(1))


READ_ONLY = const_list("READ_ONLY")
WRITE_ONLY = const_list("WRITE_ONLY")
READ_WRITE = const_list("READ_WRITE")
READ_PREFIXES = const_list("READ_PREFIXES")


def client_scope(method, path):
    """Python mirror of client_auth::client_route for spec paths ({param} segments)."""
    read = method in ("get", "head")
    if path == "/_fedi3/client/session" and method == "get":
        return "any"
    if path == "/_fedi3/client/session/revoke" and method == "post":
        return "any"
    if read and path == "/_fedi3/conference/poll":
        return "write"
    scope = "read" if read else "write"
    if path.startswith("/_fedi3/"):
        rest = path[len("/_fedi3/"):]
        if rest in READ_WRITE:
            return scope
        if read:
            if rest in READ_ONLY or rest == "follow_requests":
                return scope
            if any(rest.startswith(p) and len(rest) > len(p) for p in READ_PREFIXES):
                return scope
            return None
        if rest in WRITE_ONLY:
            return scope
        if rest.startswith("follow_requests/") and rest.endswith(("/approve", "/reject")):
            return scope
        return None
    m = re.match(r"^/users/\{username\}(/.*)$", path)
    if m and not read:
        tail = m.group(1)
        if tail in ("/outbox", "/media") or (tail.startswith("/media/") and tail.endswith("/poster")):
            return scope
    return None


def main():
    fix = "--fix" in sys.argv
    lines = SPEC.read_text().splitlines(keepends=True)
    out, problems = [], []
    path = None
    i = 0
    in_paths = False
    while i < len(lines):
        line = lines[i]
        if line.startswith("paths:"):
            in_paths = True
        elif re.match(r"^\S", line):
            in_paths = False
        pm = re.match(r"^  (/\S*):\s*$", line)
        if in_paths and pm:
            path = pm.group(1)
        mm = re.match(r"^    (get|post|put|delete|head|patch):\s*$", line)
        if in_paths and path and mm:
            method = mm.group(1)
            # Collect the operation body.
            j = i + 1
            while j < len(lines) and (lines[j].startswith("      ") or not lines[j].strip()):
                j += 1
            body = "".join(lines[i + 1 : j])
            want = client_scope(method, path)
            if path.startswith("/users/{username}/_fedi3"):
                want = None  # relay forwarding route, documented separately
            got = re.search(r"^      x-fedi3-client-scope: (\w+)", body, re.M)
            got = got.group(1) if got else None
            if got is not None:
                sec = re.search(r"^      security:(.*(?:\n        .*)*)", body, re.M)
                if sec is None or "clientToken" not in sec.group(1):
                    problems.append(f"{method.upper()} {path}: marked but security lacks clientToken")
            if want != got:
                if fix and got is None and want is not None:
                    sec = re.search(r"^      security:(.*(?:\n        .*)*)", body, re.M)
                    extra = ""
                    if sec is None:
                        extra = "      security: [{internalToken: []}, {clientToken: []}]\n"
                    elif "clientToken" not in sec.group(1):
                        problems.append(f"{method.upper()} {path}: add clientToken to security by hand")
                    out.append(line)
                    out.append(extra + f"      x-fedi3-client-scope: {want}\n")
                    out.extend(lines[i + 1 : j])
                    i = j
                    continue
                problems.append(f"{method.upper()} {path}: spec says {got}, core allows {want}")
            out.append(line)
            out.extend(lines[i + 1 : j])
            i = j
            continue
        out.append(line)
        i += 1
    if fix:
        SPEC.write_text("".join(out))
    for p in problems:
        print(p)
    sys.exit(1 if problems else 0)


if __name__ == "__main__":
    main()
