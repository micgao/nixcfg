"""Tests for letta-token. Run: nix run .#letta-token.tests"""

import os
import stat
import subprocess
import sys
import tempfile
import unittest

EXE = os.environ.get("LETTA_TOKEN", "letta-token")


def run(*args):
    subprocess.run([EXE, *args], check=True)


class EnsureToken(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.token = os.path.join(self.tmp, "sub", "token")

    def read(self):
        with open(self.token) as f:
            return f.read()

    def test_mints_token_with_modes(self):
        run(self.token, "--dir-mode", "700", "--file-mode", "600")
        token = self.read()
        self.assertEqual(len(token), 43)
        self.assertNotIn("=", token)
        self.assertEqual(
            stat.S_IMODE(os.stat(self.token).st_mode), 0o600)
        self.assertEqual(
            stat.S_IMODE(os.stat(os.path.dirname(self.token)).st_mode),
            0o700)

    def test_existing_token_is_kept(self):
        run(self.token)
        first = self.read()
        run(self.token)
        self.assertEqual(self.read(), first)

    def test_empty_token_is_reminted(self):
        run(self.token)
        with open(self.token, "w"):
            pass
        run(self.token)
        self.assertEqual(len(self.read()), 43)

    def test_alnum_charset(self):
        run(self.token, "--alnum")
        token = self.read()
        self.assertTrue(token.isalnum())
        self.assertGreaterEqual(len(token), 38)


if __name__ == "__main__":
    unittest.main()
