"""Household wrappers: household-letta and porch-chat.

One program, two names. Configuration arrives as PUCK_WRAPPERS_*
environment variables, set by package.nix (makeWrapperArgs).

- household-letta: the letta CLI against the household backend state. Runs
  as the calling user (no re-exec: the household state at
  /persist/letta-household is micgao-owned 0700), with HOME pointed at the
  household root, since the CLI finds its local-backend state under
  $HOME/.letta.
- porch-chat: re-executes itself as puck via sudo (micgao and root may sudo
  to puck without a password; see nixos/system/sudo.nix), sets her session
  environment (XDG_RUNTIME_DIR and the D-Bus address default under her
  /run/user), chdirs to her home, then execs the porch-chat client.

Dispatch: the store's exec wrapper runs the script as
`.<name>-wrapped`, so argv[0] may be the hidden wrapped path rather than
the bin name — the name is normalized before dispatch, and the re-exec
resolves the visible sibling bin.
"""

import os
import pwd
import shutil
import sys


def dispatch_name(argv0: str) -> str:
    name = os.path.basename(argv0)
    if name.startswith("."):
        name = name[1:]
    if name.endswith("-wrapped"):
        name = name[: -len("-wrapped")]
    return name


def self_path(argv0: str, name: str) -> str:
    """The visible bin to re-exec: the sibling of a hidden wrapped script,
    or argv[0] resolved on PATH."""
    if os.path.sep in argv0:
        return os.path.join(os.path.dirname(os.path.abspath(argv0)), name)
    return shutil.which(argv0) or argv0


def as_puck(name, args):
    """Re-exec as puck; return True when already puck."""
    if pwd.getpwuid(os.geteuid()).pw_name == "puck":
        return True
    try:
        os.chdir("/")
    except OSError:
        pass
    selfp = self_path(sys.argv[0], name)
    os.execvp("sudo", ["sudo", "-u", "puck", "-H", "--", selfp, *args])
    return False


def session_env():
    env = os.environ
    os.chdir(env["PUCK_WRAPPERS_HOME"])
    runtime = env.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}"
    env["XDG_RUNTIME_DIR"] = runtime
    if not env.get("DBUS_SESSION_BUS_ADDRESS"):
        env["DBUS_SESSION_BUS_ADDRESS"] = f"unix:path={runtime}/bus"


def main():
    argv0 = sys.argv[0]
    name = dispatch_name(argv0)
    args = sys.argv[1:]
    env = os.environ
    if name == "porch-chat":
        if not as_puck(name, args):
            return 1
        session_env()
        porch = env["PUCK_WRAPPERS_PORCH"]
        os.execv(porch, [porch, *args])
    elif name == "household-letta":
        letta = env["PUCK_WRAPPERS_LETTA"]
        os.environ["HOME"] = env["PUCK_WRAPPERS_HOUSEHOLD_HOME"]
        os.execv(letta, [letta, *args])
    return 1


if __name__ == "__main__":
    sys.exit(main())
