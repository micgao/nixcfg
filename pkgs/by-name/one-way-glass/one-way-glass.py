"""Give micgao read access to Puck's home; see docs/features.md#one-way-glass.

Usage: one-way-glass [ROOT]   (ROOT defaults to /persist/puck)
"""

import os
import pwd
import stat
import subprocess
import sys

ROOT = "/persist/puck"
OWNER = "puck"
READER = "micgao"
BATCH = 500

# Relative to ROOT; each is skipped whole, file or directory.
SECRET_PATHS = {
    ".msmtprc",
    ".gnupg/private-keys-v1.d",
    ".password-store",
    ".config/letta-app-server/token",
    ".config/slork/app-server.token",
    ".config/porch-chat/slork-token",
    ".config/goodfellow/env",
    ".config/antigravity/credential-user-scope",
    ".config/protonmail",
    ".local/share/protonmail",
    ".local/share/agent-browser",
    ".agent-browser/.encryption-key",
    ".claude/.credentials.json",
    ".codex/auth.json",
    ".grok/auth.json",
    ".gemini/antigravity-cli/antigravity-oauth-token",
    ".ollama/id_ed25519",
    ".fly/config.yml",
}
# Anywhere under ROOT.
SECRET_SUFFIXES = (
    "/.letta/lc-local-backend/secrets",
    "/.letta/lc-local-backend/providers/auth.json",
)
SECRET_NAMES = {"Cookies", "Login Data"}


def is_secret(root, path, st):
    name = os.path.basename(path)
    if name in SECRET_NAMES or path.endswith(SECRET_SUFFIXES):
        return True
    rel = path[len(root) + 1:]
    if rel in SECRET_PATHS:
        return True
    if rel.startswith(".claude/sessions/") and name.endswith(".key"):
        return True
    return (
        rel.startswith(".ssh/")
        and stat.S_ISREG(st.st_mode)
        and not name.endswith(".pub")
        and not name.startswith("known_hosts")
        and name != "config"
    )


def walk(top, prune=None):
    """Yield (path, lstat, pruned) depth-first, parents first.

    Never follows symlinks, does not descend into another filesystem or
    into a pruned entry, and skips anything that vanishes or is unreadable.
    """
    try:
        st = os.lstat(top)
    except OSError:
        return
    dev = st.st_dev
    stack = [(top, st)]
    while stack:
        path, st = stack.pop()
        pruned = bool(prune and prune(path, st))
        yield path, st, pruned
        if pruned or not stat.S_ISDIR(st.st_mode) or st.st_dev != dev:
            continue
        try:
            entries = list(os.scandir(path))
        except OSError:
            continue
        for entry in entries:
            try:
                stack.append((entry.path, entry.stat(follow_symlinks=False)))
            except OSError:
                pass


def setfacl(args, paths):
    # A file that vanished mid-walk is not a failure.
    for i in range(0, len(paths), BATCH):
        subprocess.run(
            ["setfacl", *args, *paths[i:i + BATCH]],
            stderr=subprocess.DEVNULL,
        )


def acl_lines(path, quiet=True):
    result = subprocess.run(
        ["getfacl", "-cp", path],
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL if quiet else None,
        text=True,
        errors="surrogateescape",
    )
    return result.returncode, result.stdout.splitlines()


def main(argv):
    root = argv[1].rstrip("/") if len(argv) > 1 else ROOT
    uid = pwd.getpwnam(OWNER).pw_uid
    grant, defaults, hits = [], [], []

    def prune(path, st):
        return is_secret(root, path, st)

    for path, st, secret in walk(root, prune):
        if secret:
            hits.append(path)
        elif st.st_uid == uid and not stat.S_ISLNK(st.st_mode):
            grant.append(path)
            if stat.S_ISDIR(st.st_mode):
                defaults.append(path)
    setfacl(["-m", f"u:{READER}:rX"], grant)
    setfacl(["-d", "-m", f"u:{READER}:rX"], defaults)

    # Take back grants a secret already carries, from an earlier run or
    # from inheritance.
    leaks = False
    for hit in hits:
        dirs, files = [], []
        for path, st, _ in walk(hit):
            if st.st_uid != uid:
                continue
            if stat.S_ISDIR(st.st_mode):
                dirs.append(path)
            elif not stat.S_ISLNK(st.st_mode):
                files.append(path)
        setfacl(["-x", f"u:{READER},d:u:{READER}"], dirs)
        setfacl(["-x", f"u:{READER}"], files)
        if os.path.exists(hit):
            _, lines = acl_lines(hit)
            if any(line.startswith(f"user:{READER}:") for line in lines):
                print(f"still shared: {hit}", file=sys.stderr)
                leaks = True

    code, lines = acl_lines(root, quiet=False)
    if code != 0 or f"user:{READER}:r-x" not in lines:
        return 1
    return 1 if leaks else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
