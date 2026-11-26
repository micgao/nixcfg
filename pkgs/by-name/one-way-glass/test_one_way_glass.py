"""Run one-way-glass against a fake tree. Must run as puck.

The script under test is $ONE_WAY_GLASS, else one-way-glass.py beside this
file. Needs getfacl/setfacl on PATH and a temp dir that supports ACLs.
"""

import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
if "ONE_WAY_GLASS" in os.environ:
    GLASS = [os.environ["ONE_WAY_GLASS"]]
else:
    GLASS = [sys.executable, os.path.join(HERE, "one-way-glass.py")]

DIRS = ["", "notes", "notes/sub", ".ssh", ".codex", "browser/profile"]
SHARED_FILES = [
    "notes/a.txt",
    ".ssh/id_ed25519.pub",
    ".ssh/known_hosts",
    ".ssh/config",
]
SECRETS = [
    ".ssh/id_ed25519",
    ".codex/auth.json",
    "browser/profile/Cookies",
    ".password-store",
    ".password-store/x.gpg",
]


def facl(path):
    out = subprocess.run(
        ["getfacl", "-cp", path], check=True, capture_output=True, text=True
    ).stdout
    return out.splitlines()


def micgao(path):
    """micgao's effective access permissions on path, or None."""
    for line in facl(path):
        if line.startswith("user:micgao:"):
            perms = line.split("\t")[0].split(":")[2]
            if "#effective:" in line:
                perms = line.split("#effective:")[1]
            return perms
    return None


def setfacl(*args):
    subprocess.run(["setfacl", *args], check=True)


def touch(path, mode=0o644):
    with open(path, "w") as f:
        f.write("x\n")
    os.chmod(path, mode)


class OneWayGlass(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="one-way-glass-")
        self.root = os.path.join(self.tmp, "puck")
        for d in DIRS:
            os.makedirs(self.p(d), exist_ok=True)
        for f in SHARED_FILES + SECRETS[1:3]:
            touch(self.p(f))
        touch(self.p(".ssh/id_ed25519"), 0o600)
        touch(self.p("notes/sub/run.sh"), 0o755)
        os.symlink("notes/a.txt", self.p("link"))
        # Stale grants from an earlier, looser run.
        setfacl("-m", "u:micgao:r", self.p(".codex/auth.json"))
        os.mkdir(self.p(".password-store"))
        setfacl("-m", "u:micgao:rx", self.p(".password-store"))
        setfacl("-d", "-m", "u:micgao:rx", self.p(".password-store"))
        touch(self.p(".password-store/x.gpg"))

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def p(self, rel):
        return os.path.join(self.root, rel) if rel else self.root

    def run_glass(self, root=None):
        return subprocess.run(
            GLASS + [root or self.root], capture_output=True, text=True
        )

    def assert_shared(self):
        for d in DIRS:
            self.assertEqual(micgao(self.p(d)), "r-x", d)
            self.assertIn("default:user:micgao:r-x", facl(self.p(d)), d)
        for f in SHARED_FILES:
            self.assertEqual(micgao(self.p(f)), "r--", f)
        self.assertEqual(micgao(self.p("notes/sub/run.sh")), "r-x")

    def assert_secrets_clean(self):
        for s in SECRETS:
            micgao = [ln for ln in facl(self.p(s)) if "user:micgao:" in ln]
            self.assertEqual(micgao, [], s)

    def assert_never_rwx(self):
        for dirpath, dirnames, filenames in os.walk(self.root):
            for name in dirnames + filenames:
                path = os.path.join(dirpath, name)
                if os.path.islink(path):
                    continue
                self.assertNotEqual(micgao(path), "rwx", path)

    def test_first_run_shares_and_strips(self):
        r = self.run_glass()
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assert_shared()
        self.assert_secrets_clean()
        self.assert_never_rwx()

    def test_second_run_exits_0_and_retakes_rewritten_secret(self):
        self.assertEqual(self.run_glass().returncode, 0)
        # Created after the run: inherits the default ACL.
        touch(self.p("notes/new.txt"))
        os.remove(self.p(".codex/auth.json"))
        touch(self.p(".codex/auth.json"))
        self.assertEqual(micgao(self.p("notes/new.txt")), "r--")
        self.assertEqual(micgao(self.p(".codex/auth.json")), "r--")
        r = self.run_glass()
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assert_shared()
        self.assert_secrets_clean()
        self.assert_never_rwx()

    def test_missing_root_exits_1(self):
        r = self.run_glass(os.path.join(self.tmp, "absent"))
        self.assertEqual(r.returncode, 1)


if __name__ == "__main__":
    unittest.main(verbosity=2)
