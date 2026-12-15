"""Tests for fix-sbcl-core.py.

Run: nix run .#nodecode.tests.core
Builds synthetic runtime-plus-image files shaped like an SBCL
executable and checks that the fixer rewrites the trailer after
growth, is a no-op without growth, and refuses what it cannot
repair. The real ELF surgery it stands in for is patchelf growing
the file between the runtime and the image.
"""

import os
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest

FIXER = os.environ.get("SBCL_CORE_FIXER", "fix-sbcl-core.py")
TRAILER = struct.Struct("<QQ")
MAGIC = 0x5342434C  # SBCL's CORE_MAGIC, "LBCS" on disk
IMAGE = struct.pack("<QQQ", MAGIC, 3, 4)  # 24 bytes, starts with the magic


def make_exe(path, runtime=b"runtime", pad=4096, magic=MAGIC):
    """Write a file shaped like an SBCL executable: junk, image, trailer.

    Returns the image's file offset.
    """
    image_at = len(runtime) + pad
    with open(path, "wb") as f:
        f.write(runtime)
        f.write(b"\0" * pad)
        f.write(IMAGE)
        f.write(TRAILER.pack(image_at, magic))
    return image_at


def grow(path, at, size):
    """Insert size zero bytes at offset at, moving everything after it."""
    with open(path, "rb") as f:
        data = f.read()
    with open(path, "wb") as f:
        f.write(data[:at] + b"\0" * size + data[at:])


def run_fixer(pristine, patched):
    return subprocess.run(
        [sys.executable, FIXER, pristine, patched],
        capture_output=True,
        text=True,
        check=False,
    )


def trailer_of(path):
    with open(path, "rb") as f:
        f.seek(-TRAILER.size, 2)
        return TRAILER.unpack(f.read(TRAILER.size))


class Trailer(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = self.tmp.name
        self.pristine = os.path.join(self.dir, "pristine")
        self.patched = os.path.join(self.dir, "patched")
        self.image_at = make_exe(self.pristine)

    def grown_copy(self, at=2, size=4096):
        shutil.copy(self.pristine, self.patched)
        grow(self.patched, at=at, size=size)

    def test_growth_moves_the_offset(self):
        self.grown_copy()

        result = run_fixer(self.pristine, self.patched)
        self.assertEqual(result.returncode, 0, result.stderr)

        offset, magic = trailer_of(self.patched)
        self.assertEqual(offset, self.image_at + 4096)
        self.assertEqual(magic, MAGIC)
        with open(self.patched, "rb") as f:
            f.seek(offset)
            self.assertEqual(f.read(8), struct.pack("<Q", MAGIC))

    def test_no_growth_is_a_noop(self):
        shutil.copy(self.pristine, self.patched)
        with open(self.patched, "rb") as f:
            before = f.read()

        result = run_fixer(self.pristine, self.patched)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("did not move", result.stdout)

        with open(self.patched, "rb") as f:
            self.assertEqual(f.read(), before)

    def test_second_run_changes_nothing(self):
        self.grown_copy(at=0, size=8192)
        self.assertEqual(run_fixer(self.pristine, self.patched).returncode, 0)

        with open(self.patched, "rb") as f:
            once = f.read()
        self.assertEqual(run_fixer(self.pristine, self.patched).returncode, 0)
        with open(self.patched, "rb") as f:
            self.assertEqual(f.read(), once)

    def test_refuses_a_file_without_a_trailer(self):
        with open(self.patched, "wb") as f:
            f.write(b"not an sbcl executable at all")

        result = run_fixer(self.pristine, self.patched)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("trailer", result.stderr)

    def test_refuses_when_the_image_is_gone(self):
        # something rewrote the file and dropped the image entirely
        self.grown_copy()
        with open(self.patched, "rb") as f:
            data = f.read()
        with open(self.patched, "wb") as f:
            f.write(data[:-40] + data[-16:])  # image out, stale offset kept

        result = run_fixer(self.pristine, self.patched)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("refusing to guess", result.stderr)


if __name__ == "__main__":
    unittest.main()
