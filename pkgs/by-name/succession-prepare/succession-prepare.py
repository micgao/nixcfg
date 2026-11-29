"""Prepare a succession candidate's state directory.

Usage: succession-prepare STATE_DIR

Mints the candidate's app-server.token (letters and digits, mode 600)
when missing or empty, creates the r/bootstrap scopes, and points
`current` at r/bootstrap when it does not exist yet. Replaces the
service-level preStart shell in succession-candidates.nix.
"""

import base64
import os
import sys
import tempfile

SCOPES = ("backend", "home", "telemetry")


def mint(path):
    if os.path.isfile(path) and os.path.getsize(path) > 0:
        return
    text = base64.b64encode(os.urandom(32)).decode("ascii")
    token = "".join(c for c in text if c.isalnum())
    fd, tmp = tempfile.mkstemp(dir=os.path.dirname(path),
                               prefix=".token.")
    try:
        os.write(fd, token.encode("ascii"))
    finally:
        os.close(fd)
    os.replace(tmp, path)
    os.chmod(path, 0o600)


def prepare(state_dir):
    os.makedirs(state_dir, exist_ok=True)
    mint(os.path.join(state_dir, "app-server.token"))
    for scope in SCOPES:
        os.makedirs(os.path.join(state_dir, "r", "bootstrap", scope),
                    exist_ok=True)
    current = os.path.join(state_dir, "current")
    if not os.path.exists(current):
        os.symlink("r/bootstrap", current)


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    if len(argv) != 1:
        print("usage: succession-prepare STATE_DIR", file=sys.stderr)
        return 2
    prepare(argv[0])
    return 0


if __name__ == "__main__":
    sys.exit(main())
