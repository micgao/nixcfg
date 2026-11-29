"""Tests for puck-wrappers.

Run: nix run .#puck-wrappers.tests
The sandbox cannot create a puck user, so these cover the dispatch logic at
module level (with execs intercepted) and porch-chat's real re-exec as puck
via the built binary with a fake sudo on PATH.
"""

import importlib.util
import os
import sys
import subprocess
import tempfile
import unittest
from unittest import mock

BIN = os.environ.get("PUCK_WRAPPERS_BIN", "puck-wrappers-bin")
SRC = os.environ.get("PUCK_WRAPPERS_PY", "puck-wrappers.py")


def load_module():
    spec = importlib.util.spec_from_file_location("pw", SRC)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class DispatchName(unittest.TestCase):
    def test_bin_name(self):
        pw = load_module()
        self.assertEqual(pw.dispatch_name("/x/bin/porch-chat"), "porch-chat")
        self.assertEqual(pw.dispatch_name("household-letta"),
                         "household-letta")

    def test_hidden_wrapped_script(self):
        # The store's exec wrapper runs the script as .<name>-wrapped.
        pw = load_module()
        self.assertEqual(
            pw.dispatch_name(
                "/nix/store/x-puck-wrappers/bin/.porch-chat-wrapped"),
            "porch-chat")
        self.assertEqual(
            pw.dispatch_name(
                "/nix/store/x-puck-wrappers/bin/.household-letta-wrapped"),
            "household-letta")


class SelfPath(unittest.TestCase):
    def test_sibling_of_wrapped_script(self):
        pw = load_module()
        got = pw.self_path("/nix/store/x/bin/.porch-chat-wrapped",
                           "porch-chat")
        self.assertEqual(got, "/nix/store/x/bin/porch-chat")

    def test_bare_name_resolves_on_path(self):
        pw = load_module()
        got = pw.self_path("porch-chat", "porch-chat")
        self.assertTrue(os.path.sep in got, got)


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
            {"PUCK_WRAPPERS_LETTA": "/fake/letta",
             "PUCK_WRAPPERS_HOUSEHOLD_HOME": "/persist/letta-household"})
        self.assertEqual(seen.get("path"), "/fake/letta")
        self.assertEqual(seen.get("args"), ["/fake/letta", "--x"])
        self.assertEqual(os.environ.get("HOME"), "/persist/letta-household")

    def test_no_sudo_in_dispatch(self):
        # household-letta must not reach the sudo re-exec: as_puck is not
        # called in its branch, verified by execv seeing the letta binary.
        seen = self.run_main(
            ["/x/bin/.household-letta-wrapped", "--y"],
            {"PUCK_WRAPPERS_LETTA": "/fake/letta",
             "PUCK_WRAPPERS_HOUSEHOLD_HOME": "/persist/letta-household"})
        self.assertEqual(seen.get("path"), "/fake/letta")


class ReExec(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.mkdtemp()
        self.out = os.path.join(tmp, "sudo-args")
        sudo = os.path.join(tmp, "sudo")
        with open(sudo, "w") as f:
            f.write("#!/bin/sh\n"
                    f"printf '%s' \"$*\" > {self.out}\n")
        os.chmod(sudo, 0o755)
        self.env = {**os.environ,
                    "PATH": tmp + ":" + os.environ["PATH"]}

    def test_porch_chat_reexecs_as_puck(self):
        # Whoever runs the tests is not puck, so porch-chat must hand
        # itself to sudo -u puck with the visible bin path unchanged.
        if os.environ.get("USER") == "puck":
            self.skipTest("running as puck")
        subprocess.run([os.path.join(BIN, "porch-chat"), "a b"],
                       env=self.env, check=True)
        with open(self.out) as f:
            got = f.read()
        self.assertTrue(got.startswith("-u puck -H -- "), got)
        self.assertTrue(got.endswith("porch-chat a b"), got)
        self.assertIn("/bin/porch-chat", got)  # visible bin, not .-wrapped


if __name__ == "__main__":
    unittest.main()
