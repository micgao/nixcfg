"""Tests for slork-door / slork-talk / slork-chat.

Run: nix run .#slork-door.tests
Builds a fake door directory, a fake node and a fake porch-chat in a
temp dir and checks the wrappers' env plumbing and exit codes.
"""

import os
import stat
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
    "for k in ('SLORK_AGENT', 'SLORK_TOKEN', 'SLORK_TOKEN_FILE',\n"
    "          'PUCK_APP_URL', 'PUCK_TOKEN_FILE',\n"
    "          'PUCK_CHAT_AGENT_ID', 'PORCH_CHAT_STATE'):\n"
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
        fake_exe(os.path.join(bin_dir, "node"), ECHO_ENV)
        self.porch = os.path.join(tmp, "porch-chat")
        fake_exe(self.porch, ECHO_ENV)
        self.token = os.path.join(tmp, "token")
        with open(self.token, "w") as f:
            f.write("sekrit\n")
        self.env = {
            **os.environ,
            "PATH": bin_dir + ":" + os.environ["PATH"],
            "SLORK_DOOR_DIR": self.door_dir,
            "SLORK_DOOR_AGENT": "agent-test",
            "SLORK_DOOR_TOKEN_FILE": self.token,
            "SLORK_DOOR_URL": "ws://127.0.0.1:9999",
            "SLORK_DOOR_PORCH_CHAT": self.porch,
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
        self.assertIn("talk.mjs hello there", r.stdout)

    def test_door_missing_body_is_127(self):
        os.unlink(os.path.join(self.door_dir, "talk.mjs"))
        r = self.call("slork-door")
        self.assertEqual(r.returncode, 127)

    def test_door_unreadable_token_is_77(self):
        env = {**self.env, "SLORK_DOOR_TOKEN_FILE": "/nonexistent/tok"}
        r = self.call("slork-talk", env=env)
        self.assertEqual(r.returncode, 77)

    def test_chat_env_defaults(self):
        r = self.call("slork-chat")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("PUCK_APP_URL=ws://127.0.0.1:9999", r.stdout)
        self.assertIn("PUCK_CHAT_AGENT_ID=agent-test", r.stdout)
        self.assertTrue(os.path.isdir(
            os.path.join(self.env["HOME"], ".local", "state",
                         "slork-chat")))


if __name__ == "__main__":
    unittest.main()
