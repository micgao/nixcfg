"""Tests for slork-door / slork-talk.

Run: nix run .#slork-door.tests
Builds a fake door directory and a fake node in a temp dir and
checks the wrappers' env plumbing and exit codes.
"""

import os
import subprocess
import sys
import tempfile
import unittest

BIN = os.environ.get("SLORK_DOOR_BIN", "slork-door-bin")


def fake_exe(path, body):
    with open(path, "w") as f:
        f.write("#!/usr/bin/env python3\n" + body)
    os.chmod(path, 0o755)


ECHO_ENV = (
    "import os, sys\n"
    "for k in ('SLORK_AGENT', 'SLORK_TOKEN', 'SLORK_TOKEN_FILE'):\n"
    "    print(k + '=' + os.environ.get(k, ''))\n"
    "print('ARGS=' + ' '.join(sys.argv[1:]))\n"
)


class Door(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.mkdtemp()
        self.door_dir = os.path.join(tmp, "door")
        os.makedirs(self.door_dir)
        fake_exe(os.path.join(self.door_dir, "talk.mjs"), "")
        fake_exe(os.path.join(self.door_dir, "slork-talk.mjs"), "")
        bin_dir = os.path.join(tmp, "bin")
        os.makedirs(bin_dir)
        # The fake node runs under this test's own interpreter: a
        # /usr/bin/env python3 shebang is not on PATH in the test env.
        node = os.path.join(bin_dir, "node")
        fake_exe(node, ECHO_ENV)
        with open(node) as f:
            body = f.read()
        with open(node, "w") as f:
            f.write("#!" + sys.executable + "\n" + body.split("\n", 1)[1])
        self.token = os.path.join(tmp, "token")
        with open(self.token, "w") as f:
            f.write("sekrit\n")
        self.env = {
            **os.environ,
            "PATH": bin_dir + ":" + os.environ["PATH"],
            "SLORK_DOOR_DIR": self.door_dir,
            "SLORK_DOOR_AGENT": "agent-test",
            "SLORK_DOOR_TOKEN_FILE": self.token,
            "SLORK_DOOR_NODE": os.path.join(bin_dir, "node"),
            "HOME": tmp,
        }
        for key in ("SLORK_TOKEN", "SLORK_AGENT", "SLORK_TOKEN_FILE"):
            self.env.pop(key, None)

    def call(self, name, *args, env=None):
        return subprocess.run(
            [os.path.join(BIN, name), *args],
            env=env or self.env, capture_output=True, text=True)

    def test_door_loads_token(self):
        r = self.call("slork-door", "hello there")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("SLORK_TOKEN=sekrit", r.stdout)
        self.assertIn("SLORK_AGENT=agent-test", r.stdout)
        self.assertIn(
            os.path.join(self.door_dir, "talk.mjs") + " hello there",
            r.stdout)

    def test_talk_runs_the_talk_body(self):
        r = self.call("slork-talk")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn(
            os.path.join(self.door_dir, "slork-talk.mjs"), r.stdout)

    def test_door_missing_body_is_127(self):
        os.unlink(os.path.join(self.door_dir, "talk.mjs"))
        r = self.call("slork-door")
        self.assertEqual(r.returncode, 127)

    def test_door_unreadable_token_is_77(self):
        env = {**self.env, "SLORK_DOOR_TOKEN_FILE": "/nonexistent/tok"}
        r = self.call("slork-talk", env=env)
        self.assertEqual(r.returncode, 77)


if __name__ == "__main__":
    unittest.main()
