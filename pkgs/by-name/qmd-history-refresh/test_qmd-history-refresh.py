"""Tests for qmd-history-refresh. Run: nix run .#qmd-history-refresh.tests"""

import os
import subprocess
import sys
import tempfile
import unittest

EXE = os.environ.get("QMD_HISTORY_REFRESH", "qmd-history-refresh")


def write_exe(path, body):
    with open(path, "w") as f:
        f.write("#!" + sys.executable + "\n" + body)
    os.chmod(path, 0o755)


class Refresh(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = os.path.join(self.tmp.name, "root")
        os.makedirs(os.path.join(self.root, ".qmd"))
        with open(os.path.join(self.root, ".qmd", "index.yml"), "w") as f:
            f.write("{}\n")
        self.index = os.path.join(self.root, ".qmd", "index.sqlite")
        self.log = os.path.join(self.tmp.name, "calls.log")
        self.bin = os.path.join(self.tmp.name, "bin")
        os.makedirs(self.bin)
        write_exe(
            os.path.join(self.bin, "qmd"),
            "import os, sys\n"
            f"open({self.log!r}, 'a').write(' '.join(sys.argv[1:]) + '\\n')\n"
            "if sys.argv[1:2] == ['status']:\n"
            "    print('Index: ' + os.environ.get('FAKE_INDEX', "
            f"{self.index!r}))\n"
            "sys.exit(int(os.environ.get('FAKE_QMD_RC', '0'))\n"
            "         if sys.argv[1:2] == ['embed'] else 0)\n",
        )
        self.export_py = os.path.join(self.tmp.name, "export.py")
        write_exe(
            self.export_py,
            "import os, sys\n"
            f"open({self.log!r}, 'a').write("
            "'export ' + ' '.join(sys.argv[1:]) + '\\n')\n"
            "sys.exit(int(os.environ.get('FAKE_EXPORT_RC', '0')))\n",
        )
        self.sources = os.path.join(self.tmp.name, "sources.json")
        self.env = {
            **os.environ,
            "PATH": self.bin + ":" + os.environ["PATH"],
            "QMD_INDEX_ROOT": self.root,
            "QMD_HISTORY_EXPORT": self.export_py,
            "QMD_HISTORY_SOURCES": self.sources,
        }

    def tearDown(self):
        self.tmp.cleanup()

    def call(self, **extra):
        env = {**self.env, **extra}
        return subprocess.run([EXE], env=env, capture_output=True, text=True)

    def calls(self):
        if not os.path.exists(self.log):
            return []
        with open(self.log) as f:
            return f.read().splitlines()

    def test_export_then_update_and_embed(self):
        r = self.call()
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(
            self.calls(),
            [
                "status",
                f"export --config {self.sources}",
                "update",
                "embed",
            ],
        )

    def test_missing_project_config(self):
        os.remove(os.path.join(self.root, ".qmd", "index.yml"))
        r = self.call()
        self.assertEqual(r.returncode, 1)
        self.assertIn("missing project config", r.stderr)
        self.assertEqual(self.calls(), [])

    def test_wrong_index_path(self):
        r = self.call(FAKE_INDEX="/elsewhere/.qmd/index.sqlite")
        self.assertEqual(r.returncode, 1)
        self.assertIn("expected " + self.index, r.stderr)
        self.assertEqual(self.calls(), ["status"])

    def test_export_failure_still_updates(self):
        r = self.call(FAKE_EXPORT_RC="1")
        self.assertEqual(r.returncode, 1)
        self.assertIn("update", self.calls())
        self.assertIn("embed", self.calls())

    def test_embed_failure_status(self):
        r = self.call(FAKE_QMD_RC="3")
        self.assertEqual(r.returncode, 3)


if __name__ == "__main__":
    unittest.main()
