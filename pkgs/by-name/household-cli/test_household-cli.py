"""Tests for household-cli.

Run with the source present: the wrapper is six lines that set HOME and
exec letta, so the tests exercise main() at module level with the exec
intercepted — no subprocess, no fake sudo, nothing to sandbox.
"""

import importlib.util
import os
import sys
import unittest
from unittest import mock

SRC = os.environ.get("HOUSEHOLD_CLI_SRC",
                     os.path.join(os.path.dirname(__file__),
                                  "household-letta.py"))


def load_module():
    spec = importlib.util.spec_from_file_location("hcl", SRC)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class HouseholdLetta(unittest.TestCase):
    def run_main(self, argv, env):
        pw = load_module()
        seen = {}

        def fake_execv(path, args):
            seen["path"] = path
            seen["args"] = args
            raise KeyboardInterrupt  # stop main() at the exec

        with mock.patch.object(os, "execv", fake_execv), \
             mock.patch.dict(os.environ, env), \
             mock.patch.object(sys, "argv", argv):
            try:
                pw.main()
            except KeyboardInterrupt:
                pass
        return seen

    def test_execs_letta_with_household_home(self):
        seen = self.run_main(
            ["/x/bin/household-letta", "--x"],
            {"HOUSEHOLD_CLI_LETTA": "/fake/letta",
             "HOUSEHOLD_CLI_HOME": "/persist/letta-household"})
        self.assertEqual(seen.get("path"), "/fake/letta")
        self.assertEqual(seen.get("args"), ["/fake/letta", "--x"])
        self.assertEqual(os.environ.get("HOME"), "/persist/letta-household")

    def test_args_pass_through_untouched(self):
        seen = self.run_main(
            ["/x/bin/household-letta", "cron", "list", "--json"],
            {"HOUSEHOLD_CLI_LETTA": "/fake/letta",
             "HOUSEHOLD_CLI_HOME": "/persist/letta-household"})
        self.assertEqual(seen.get("args"),
                         ["/fake/letta", "cron", "list", "--json"])

    def test_missing_config_is_a_loud_error(self):
        # No HOUSEHOLD_CLI_LETTA in the environment: KeyError, not silence.
        pw = load_module()
        with mock.patch.dict(os.environ, {}, clear=True):
            with self.assertRaises(KeyError):
                pw.main()


if __name__ == "__main__":
    unittest.main()
