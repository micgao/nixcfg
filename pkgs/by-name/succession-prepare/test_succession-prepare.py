"""Tests for succession-prepare.

Run: nix run .#succession-prepare.tests
"""

import os
import stat
import subprocess
import tempfile
import unittest

EXE = os.environ.get("SUCCESSION_PREPARE", "succession-prepare")


class Prepare(unittest.TestCase):
    def setUp(self):
        self.dir = os.path.join(tempfile.mkdtemp(), "candidate")

    def prepare(self):
        subprocess.run([EXE, self.dir], check=True)

    def test_layout_and_token(self):
        self.prepare()
        for scope in ("backend", "home", "telemetry"):
            self.assertTrue(os.path.isdir(
                os.path.join(self.dir, "r", "bootstrap", scope)))
        self.assertEqual(
            os.readlink(os.path.join(self.dir, "current")),
            "r/bootstrap")
        token = os.path.join(self.dir, "app-server.token")
        with open(token) as f:
            self.assertTrue(f.read().isalnum())
        self.assertEqual(stat.S_IMODE(os.stat(token).st_mode), 0o600)

    def test_rerun_keeps_token_and_current(self):
        self.prepare()
        token = os.path.join(self.dir, "app-server.token")
        with open(token) as f:
            first = f.read()
        other = os.path.join(self.dir, "r", "other")
        os.makedirs(other)
        os.unlink(os.path.join(self.dir, "current"))
        os.symlink("r/other", os.path.join(self.dir, "current"))
        self.prepare()
        with open(token) as f:
            self.assertEqual(f.read(), first)
        self.assertEqual(
            os.readlink(os.path.join(self.dir, "current")), "r/other")


if __name__ == "__main__":
    unittest.main()
