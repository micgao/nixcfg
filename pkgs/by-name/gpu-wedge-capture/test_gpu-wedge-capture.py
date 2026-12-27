"""Tests for gpu-wedge-capture. Run: nix run .#gpu-wedge-capture.tests"""

import os
import subprocess
import sys
import tempfile
import unittest

EXE = os.environ.get("GPU_WEDGE_CAPTURE_BIN", "gpu-wedge-capture")
BOOT = "2026-01-02T03:04:05+00:00"


class Capture(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = os.path.join(self.tmp.name, "captures")
        self.fires = os.path.join(self.tmp.name, "fires.md")
        self.bin = os.path.join(self.tmp.name, "bin")
        os.makedirs(self.bin)
        self.klog = os.path.join(self.tmp.name, "klog")
        self.full = os.path.join(self.tmp.name, "full")
        self.prev = os.path.join(self.tmp.name, "prev")
        self.write_text(self.prev, BOOT + " host kernel: Linux version\n")
        self.write_text(self.klog, "kernel: fine\n")
        self.write_text(self.full, "line 1\nReached target Power-Off\n")
        self.write_exe(
            "journalctl",
            "import os, sys\n"
            "a = sys.argv[1:]\n"
            "if a == ['-b', '-1', '--no-pager', '-o', 'short-iso']:\n"
            f"    p = {self.prev!r}\n"
            "elif a == ['-b', '-1', '-k', '--no-pager']:\n"
            f"    p = {self.klog!r}\n"
            "elif a == ['-b', '-1', '--no-pager']:\n"
            f"    p = {self.full!r}\n"
            "else:\n"
            "    sys.exit(2)\n"
            "if os.path.exists(p):\n"
            "    sys.stdout.write(open(p).read())\n",
        )
        self.write_exe(
            "date",
            "import sys\n"
            "if sys.argv[1:2] == ['-Is']:\n"
            "    print('2026-01-02T03:05:00+00:00')\n"
            "else:\n"
            "    sys.exit(2)\n",
        )
        self.write_exe("coredumpctl", "print('No coredumps found.')\n")
        self.env = dict(
            os.environ, PATH=self.bin + ":" + os.environ.get("PATH", "")
        )

    def write_text(self, path, text):
        with open(path, "w") as handle:
            handle.write(text)

    def write_exe(self, name, body):
        path = os.path.join(self.bin, name)
        self.write_text(path, "#!" + sys.executable + "\n" + body)
        os.chmod(path, 0o755)

    def run_capture(self):
        return subprocess.run(
            [EXE, self.dir, self.fires], env=self.env, capture_output=True
        )

    def out_path(self):
        return os.path.join(self.dir, f"wedge-{BOOT}.log")

    def read(self, path):
        with open(path) as handle:
            return handle.read()

    def test_wedge_capture_writes_evidence_and_fires_entry(self):
        self.write_text(self.klog, "kernel: NVIDIA: Xid 79\nkernel: fine\n")
        result = self.run_capture()
        self.assertEqual(result.returncode, 0, result.stderr)
        text = self.read(self.out_path())
        self.assertTrue(
            text.startswith(
                f"GPU wedge capture — previous boot {BOOT}, "
                "taken 2026-01-02T03:05:00+00:00\n"
            )
        )
        self.assertIn(
            "signature-hits: yes (1 hits) ; clean-shutdown-seen: yes (1 hits)",
            text,
        )
        self.assertIn("=== previous boot, full kernel log ===\n", text)
        self.assertIn("kernel: NVIDIA: Xid 79", text)
        self.assertIn("=== core dumps on record ===\n", text)
        self.assertIn("No coredumps found.", text)
        fires = self.read(self.fires)
        self.assertIn(
            f"- 2026-01-02T03:05:00+00:00 — GPU wedge evidence captured at "
            f"boot from previous boot {BOOT}: `{self.out_path()}`\n",
            fires,
        )
        self.assertTrue(fires.startswith("\n"))

    def test_unclean_shutdown_without_signature_is_captured(self):
        self.write_text(self.full, "line 1\nReboot: Power Down\n")
        result = self.run_capture()
        self.assertEqual(result.returncode, 0, result.stderr)
        text = self.read(self.out_path())
        self.assertIn(
            "signature-hits: no (0 hits) ; clean-shutdown-seen: no (0 hits)",
            text,
        )

    def test_clean_boot_without_wedge_writes_nothing(self):
        result = self.run_capture()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(os.path.exists(self.out_path()))
        self.assertFalse(os.path.exists(self.fires))

    def test_existing_capture_is_left_alone(self):
        os.makedirs(self.dir)
        self.write_text(self.out_path(), "keep me\n")
        self.write_text(self.klog, "kernel: PMU has halted\n")
        result = self.run_capture()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.read(self.out_path()), "keep me\n")
        self.assertFalse(os.path.exists(self.fires))

    def test_no_previous_boot_exits_quietly(self):
        os.remove(self.prev)
        result = self.run_capture()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(os.path.exists(self.fires))

    def test_only_the_last_300_lines_are_saved(self):
        lines = [f"line {i}" for i in range(1, 306)]
        self.write_text(self.full, "\n".join(lines) + "\n")
        self.write_text(self.klog, "kernel: GPU is probably locked\n")
        result = self.run_capture()
        self.assertEqual(result.returncode, 0, result.stderr)
        text = self.read(self.out_path())
        self.assertNotIn("line 5\n", text)
        self.assertIn("line 6\n", text)
        self.assertIn("line 305\n", text)


if __name__ == "__main__":
    unittest.main()
