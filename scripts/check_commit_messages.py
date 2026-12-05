#!/usr/bin/env python3
"""Fail when a commit subject in a range is not a Conventional Commit.

Subjects must read `type(scope)!: subject`, where the scope and `!` are
optional. Allowed scopes are parsed from the "Scopes in use:" sentence in
CONTRIBUTING.md so that document stays the single source; allowed types live
in TYPES below, and CONTRIBUTING.md points here for them. Merge commits are
skipped. Uses only the Python standard library.

    python3 scripts/check_commit_messages.py origin/main..HEAD
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parent.parent
CONTRIBUTING = REPO_ROOT / "CONTRIBUTING.md"
TYPES = (
    "build", "chore", "ci", "docs", "feat", "fix",
    "perf", "refactor", "revert", "style", "test",
)
SUBJECT = re.compile(r"^(?P<type>[a-z]+)(?:\((?P<scope>[^()\s]+)\))?!?: \S")
SCOPES_SENTENCE = re.compile(r"Scopes in use:(?P<list>.*?)\.\s*$", re.S | re.M)


def load_scopes(contributing: Path) -> set[str]:
    """Read the backticked scope names from CONTRIBUTING.md."""
    match = SCOPES_SENTENCE.search(contributing.read_text(encoding="utf-8"))
    scopes = set(re.findall(r"`([^`]+)`", match.group("list"))) if match else set()
    if not scopes:
        raise ValueError(f'{contributing}: no "Scopes in use:" list found')
    return scopes


def problem(subject: str, scopes: set[str]) -> str | None:
    """Return why a subject is rejected, or None when it is valid."""
    match = SUBJECT.match(subject)
    if not match:
        return "expected `type(scope)!: subject`"
    if match.group("type") not in TYPES:
        return f"type {match.group('type')!r} is not one of {', '.join(TYPES)}"
    scope = match.group("scope")
    if scope is not None:
        unknown = [part for part in scope.split(",") if part not in scopes]
        if unknown:
            return f"scope {', '.join(unknown)!r} is not listed in CONTRIBUTING.md"
    return None


def subjects(revision_range: str) -> list[tuple[str, str]]:
    output = subprocess.check_output(
        ["git", "log", "--no-merges", "--format=%h%x00%s", revision_range],
        cwd=REPO_ROOT,
        text=True,
        encoding="utf-8",
    )
    return [tuple(line.split("\0", 1)) for line in output.splitlines() if line]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("range", help="git revision range, e.g. origin/main..HEAD")
    args = parser.parse_args()

    try:
        scopes = load_scopes(CONTRIBUTING)
        commits = subjects(args.range)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"::error::{error}", file=sys.stderr)
        return 2

    failures = 0
    for sha, subject in commits:
        reason = problem(subject, scopes)
        if reason:
            failures += 1
            print(f"::error::{sha} {subject!r}: {reason}")
    print(f"{len(commits)} commit(s) checked, {failures} rejected")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
