"""Tests for scripts/check_shell_entrypoints.py.

Run from the repository root:

    python3 -m unittest discover -s scripts/tests -p "test_shell_entrypoints.py"
"""

from __future__ import annotations

import importlib.util
import textwrap
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / "check_shell_entrypoints.py"
_spec = importlib.util.spec_from_file_location("check_shell_entrypoints", SCRIPT)
check = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(check)


def problems(source: str) -> list[tuple[int, str]]:
    return check.problems(textwrap.dedent(source))


class ShellEntrypointTest(unittest.TestCase):
    def test_modules_attributes_and_a_short_main_pass(self):
        self.assertEqual(
            problems(
                """\
                //! Shell docs.
                /* block
                   comment */
                #![allow(unused)]
                #[cfg(
                    target_os = "linux"
                )]
                mod app;
                pub(crate) mod state;
                use std::{
                    env,
                };

                fn main() {
                    let text = "{ unbalanced";
                    app::run(text)
                }
                """
            ),
            [],
        )

    def test_the_linux_shell_entry_point_passes(self):
        main_rs = check.REPO_ROOT / "apps/linux-gtk/src/main.rs"
        self.assertEqual(check.problems(main_rs.read_text(encoding="utf-8")), [])

    def test_a_helper_function_is_rejected(self):
        found = problems(
            """\
            mod app;
            fn helper() {}
            fn main() { helper() }
            """
        )
        self.assertEqual([line for line, _ in found], [2])

    def test_types_and_inline_modules_are_rejected(self):
        found = problems(
            """\
            struct State;
            mod inline {
            }
            fn main() {}
            """
        )
        self.assertEqual([line for line, _ in found], [1, 2, 3])

    def test_a_long_main_body_is_rejected(self):
        body = "\n".join("    step();" for _ in range(check.MAIN_BODY_LIMIT + 1))
        found = check.problems(f"fn main() {{\n{body}\n}}\n")
        self.assertEqual(len(found), 1)
        self.assertIn("fn main body", found[0][1])

    def test_a_main_body_at_the_limit_passes(self):
        body = "\n".join("    step();" for _ in range(check.MAIN_BODY_LIMIT))
        self.assertEqual(check.problems(f"fn main() {{\n{body}\n}}\n"), [])


if __name__ == "__main__":
    unittest.main()
