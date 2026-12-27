"""Tests for slork-heartbeat. Run: nix run .#slork-heartbeat.tests"""

import os
import subprocess
import sys
import tempfile
import unittest

EXE = os.environ.get("SLORK_HEARTBEAT_BIN", "slork-heartbeat")


class Heartbeat(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.received = os.path.join(self.tmp.name, "received")
        self.bin = os.path.join(self.tmp.name, "bin")
        os.makedirs(self.bin)
        fake = os.path.join(self.bin, "slork-talk")
        with open(fake, "w") as handle:
            handle.write(
                "#!" + sys.executable + "\n"
                "import os, sys\n"
                f"p = {self.received!r}\n"
                "open(p, 'wb').write(sys.stdin.buffer.read())\n"
                "sys.exit(int(os.environ.get('FAKE_TALK_RC', '0')))\n"
            )
        os.chmod(fake, 0o755)
        self.env = dict(
            os.environ, PATH=self.bin + ":" + os.environ.get("PATH", "")
        )

    def run_heartbeat(self, text, rc="0"):
        prompt = os.path.join(self.tmp.name, "prompt.md")
        with open(prompt, "wb") as handle:
            handle.write(text)
        env = dict(self.env, FAKE_TALK_RC=rc)
        return subprocess.run([EXE, prompt], env=env, capture_output=True)

    def received_text(self):
        with open(self.received, "rb") as handle:
            return handle.read()

    def test_strips_frontmatter_before_slork_talk(self):
        text = b"---\ndescription: her prompt\n---\n# Wake\n\nHello.\n"
        result = self.run_heartbeat(text)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.received_text(), b"# Wake\n\nHello.\n")

    def test_only_the_first_two_delimiters_count(self):
        text = b"---\na: b\n---\nbody\n---\nstill body\n"
        result = self.run_heartbeat(text)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.received_text(), b"body\n---\nstill body\n")

    def test_missing_closing_delimiter_sends_nothing(self):
        result = self.run_heartbeat(b"---\na: b\nbody\n")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.received_text(), b"")

    def test_no_delimiter_sends_nothing(self):
        result = self.run_heartbeat(b"just a body\n")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.received_text(), b"")

    def test_slork_talk_failure_is_returned(self):
        result = self.run_heartbeat(b"---\n---\nbody\n", rc="3")
        self.assertEqual(result.returncode, 3)

    def test_prompt_path_is_required(self):
        result = subprocess.run([EXE], env=self.env, capture_output=True)
        self.assertEqual(result.returncode, 2)
        self.assertFalse(os.path.exists(self.received))


if __name__ == "__main__":
    unittest.main()
