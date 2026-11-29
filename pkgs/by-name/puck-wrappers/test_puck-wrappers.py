"""Tests for puck-wrappers.

Run: nix run .#puck-wrappers.tests
The sandbox cannot create a puck user, so these cover the two things
that do not need one: the re-exec as puck via sudo (with a fake sudo),
and the remote command slork-letta builds for the Pi.
"""

import importlib.util
import os
import subprocess
import tempfile
import unittest

BIN = os.environ.get("PUCK_WRAPPERS_BIN", "puck-wrappers-bin")
SRC = os.environ.get("PUCK_WRAPPERS_PY", "puck-wrappers.py")


def load_module():
    spec = importlib.util.spec_from_file_location("pw", SRC)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class ReExec(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.mkdtemp()
        self.out = os.path.join(tmp, "sudo-args")
        sudo = os.path.join(tmp, "sudo")
        with open(sudo, "w") as f:
            f.write("#!/usr/bin/env python3\n"
                    "import sys\n"
                    f"open({self.out!r}, 'w').write("
                    "' '.join(sys.argv[1:]))\n")
        os.chmod(sudo, 0o755)
        self.env = {**os.environ,
                    "PATH": tmp + ":" + os.environ["PATH"]}

    def test_wrappers_reexec_as_puck(self):
        # Whoever runs the tests is not puck, so every name must hand
        # itself to sudo -u puck unchanged.
        if os.environ.get("USER") == "puck":
            self.skipTest("running as puck")
        for name in ("puck-shell", "puck-letta", "porch-chat",
                     "slork-letta"):
            subprocess.run([os.path.join(BIN, name), "a b"],
                           env=self.env, check=True)
            with open(self.out) as f:
                got = f.read()
            self.assertTrue(got.startswith("-u puck -H -- "), got)
            self.assertTrue(got.endswith(name + " a b"), got)


class SlorkRemote(unittest.TestCase):
    def test_remote_shape(self):
        pw = load_module()
        remote = pw.slork_remote("agent-x", [])
        self.assertTrue(remote.startswith("sudo -u slork sh -c '"))
        self.assertIn("--agent agent-x", remote)
        self.assertIn('"$@"', remote)

    def test_args_are_quoted_as_single_words(self):
        pw = load_module()
        remote = pw.slork_remote("agent-x", ["a b", "it's"])
        self.assertTrue(remote.endswith("'a b' 'it'\"'\"'s'"), remote)


if __name__ == "__main__":
    unittest.main()
