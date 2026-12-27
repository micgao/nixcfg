"""Tests for rustic-backup. Run: nix run .#rustic-backup.tests"""

import os
import subprocess
import sys
import tempfile
import unittest

EXE = os.environ.get("RUSTIC_BACKUP", "rustic-backup")


class Backup(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.mkdtemp()
        self.snaps = os.path.join(tmp, "snapshots")
        os.makedirs(self.snaps)
        self.log = os.path.join(tmp, "rustic.log")
        fake = os.path.join(tmp, "rustic")
        with open(fake, "w") as f:
            f.write("#!" + sys.executable + "\n"
                    "import sys\n"
                    f"open({self.log!r}, 'a').write("
                    "' '.join(sys.argv[1:]) + '\\n')\n")
        os.chmod(fake, 0o755)
        self.env = {**os.environ,
                    "PATH": tmp + ":" + os.environ["PATH"]}

    def call(self, *args):
        return subprocess.run([EXE, *args], env=self.env,
                              capture_output=True, text=True)

    def test_picks_latest_and_prunes(self):
        for name in ("home.20260101", "home.20260103",
                     "home.20260102", "persist.20260101"):
            os.makedirs(os.path.join(self.snaps, name))
        r = self.call(self.snaps, "home=/home", "persist=/persist")
        self.assertEqual(r.returncode, 0, r.stderr)
        with open(self.log) as f:
            lines = f.read().splitlines()
        self.assertEqual(
            lines[0],
            "backup --as-path /home "
            + os.path.join(self.snaps, "home.20260103"))
        self.assertEqual(lines[-1], "forget --prune")

    def test_missing_snapshot_fails(self):
        r = self.call(self.snaps, "home=/home")
        self.assertEqual(r.returncode, 1)
        self.assertIn("no btrbk snapshot of /home", r.stderr)


if __name__ == "__main__":
    unittest.main()
