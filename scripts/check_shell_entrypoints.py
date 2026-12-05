#!/usr/bin/env python3
"""Fail when a platform shell's main.rs holds more than an entry point.

CONTRIBUTING.md's "Shells are never one file" rule says `apps/*/src/main.rs` declares
modules and launches, nothing else. At the top level this check accepts only
blank lines, comments, attributes, `mod name;`, `use ...;`, and `fn main`
whose body is at most MAIN_BODY_LIMIT lines. Anything else is an error and the
exit code is non-zero. Uses only the Python standard library.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parent.parent
MAIN_BODY_LIMIT = 30
MOD_DECLARATION = re.compile(r"^(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*;$")
USE_START = re.compile(r"^(?:pub(?:\([^)]*\))?\s+)?use\s")
MAIN_START = re.compile(r"^(?:pub\s+)?(?:async\s+)?fn\s+main\s*\(")
LITERALS = re.compile(r'"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])\'')


def code(line: str) -> str:
    """Drop string/char literals and a trailing line comment."""
    return LITERALS.sub('""', line).split("//", 1)[0].strip()


def problems(text: str) -> list[tuple[int, str]]:
    """Return (line, message) for everything main.rs should not contain."""
    found: list[tuple[int, str]] = []
    lines = text.splitlines()
    index = 0
    in_block_comment = False
    while index < len(lines):
        number, raw = index + 1, lines[index]
        stripped = raw.strip()
        index += 1
        if in_block_comment:
            in_block_comment = "*/" not in stripped
            continue
        if stripped.startswith("/*"):
            in_block_comment = "*/" not in stripped
            continue
        line = code(raw)
        if not line or MOD_DECLARATION.match(line):
            continue
        if line.startswith("#[") or line.startswith("#!["):
            depth = line.count("[") - line.count("]")
            while depth > 0 and index < len(lines):
                follow = code(lines[index])
                depth += follow.count("[") - follow.count("]")
                index += 1
            continue
        if USE_START.match(line):
            while not line.endswith(";") and index < len(lines):
                line = code(lines[index])
                index += 1
            continue
        if MAIN_START.match(line):
            depth = line.count("{") - line.count("}")
            opened = "{" in line
            start = index
            while (depth > 0 or not opened) and index < len(lines):
                follow = code(lines[index])
                opened = opened or "{" in follow
                depth += follow.count("{") - follow.count("}")
                index += 1
            body = index - start - 1
            if body > MAIN_BODY_LIMIT:
                found.append(
                    (number, f"fn main body is {body} lines (limit {MAIN_BODY_LIMIT}); move logic into a module")
                )
            continue
        found.append((number, f"only mod/use/attributes/fn main belong in main.rs, found {stripped!r}"))
    return found


def main() -> int:
    entrypoints = sorted(REPO_ROOT.glob("apps/*/src/main.rs"))
    failures = 0
    for path in entrypoints:
        relative = path.relative_to(REPO_ROOT).as_posix()
        for line, message in problems(path.read_text(encoding="utf-8")):
            failures += 1
            print(f"::error file={relative},line={line}::{message}")
    print(f"{len(entrypoints)} shell entry point(s) checked, {failures} problem(s)")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
