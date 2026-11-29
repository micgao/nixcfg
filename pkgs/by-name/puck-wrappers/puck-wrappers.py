"""Puck's wrappers: puck-shell, puck-letta, porch-chat, slork-letta.

One program, four names (dispatch on argv[0]). Run as anyone but puck,
each re-executes itself as puck via sudo (micgao and root may sudo to
puck without a password; see nixos/system/sudo.nix). As puck, each sets
her session environment (XDG_RUNTIME_DIR and the D-Bus address default
under her /run/user) and chdirs to her home, then execs its tool:

- puck-letta: letta with the caller's arguments.
- porch-chat: porch-chat with the caller's arguments.
- puck-shell: bash inside a bubblewrap sandbox: only the store and
  /etc read-only, a tmpfs /home holding just her .letta (read-only)
  and goodfellow-vault (read-write), host network shared.
- slork-letta: letta on the Pi as slork, over ssh. The remote command
  is one string (ssh passes it to the Pi's shell); the caller's
  arguments are quoted with shlex so each survives as one word.

Configuration arrives as PUCK_WRAPPERS_* environment variables, set by
package.nix (makeWrapperArgs).
"""

import pwd
import os
import shlex
import shutil
import sys

SLORK_INNER = (
    "cd /var/lib/slork/workspace && HOME=/var/lib/slork "
    "PATH=/usr/local/bin:/usr/bin:/bin "
    "exec /opt/nodejs/bin/letta --backend local --agent {agent} \"$@\""
)


def slork_remote(agent, args):
    inner = SLORK_INNER.format(agent=agent)
    quoted = " ".join(shlex.quote(a) for a in args)
    return f"sudo -u slork sh -c '{inner}' _ {quoted}".strip()


def as_puck(name, args):
    """Re-exec as puck; return True when already puck."""
    if pwd.getpwuid(os.geteuid()).pw_name == "puck":
        return True
    try:
        os.chdir("/")
    except OSError:
        pass
    self_path = shutil.which(sys.argv[0]) or sys.argv[0]
    os.execvp("sudo", ["sudo", "-u", "puck", "-H", "--",
                       self_path, *args])
    return False


def session_env():
    env = os.environ
    os.chdir(env["PUCK_WRAPPERS_HOME"])
    runtime = env.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}"
    env["XDG_RUNTIME_DIR"] = runtime
    if not env.get("DBUS_SESSION_BUS_ADDRESS"):
        env["DBUS_SESSION_BUS_ADDRESS"] = f"unix:path={runtime}/bus"


def puck_shell(args):
    env = os.environ
    home = env["PUCK_WRAPPERS_HOME"]
    bwrap = env["PUCK_WRAPPERS_BWRAP"]
    argv = [
        bwrap,
        "--unshare-all",
        "--share-net",
        "--die-with-parent",
        "--ro-bind", "/nix/store", "/nix/store",
        "--ro-bind", "/etc", "/etc",
        "--dev", "/dev",
        "--proc", "/proc",
        "--tmpfs", "/tmp",
        "--tmpfs", "/run",
        "--ro-bind", "/run/systemd/resolve", "/run/systemd/resolve",
        "--ro-bind", "/persist/userborn/passwd",
        "/persist/userborn/passwd",
        "--ro-bind", "/persist/userborn/group",
        "/persist/userborn/group",
        "--tmpfs", "/home",
        "--dir", home,
        "--ro-bind", home + "/.letta", home + "/.letta",
        "--bind", home + "/goodfellow-vault",
        home + "/goodfellow-vault",
        "--chdir", home,
        "--clearenv",
        "--setenv", "HOME", home,
        "--setenv", "USER", "puck",
        "--setenv", "TERM", env.get("TERM") or "xterm-256color",
        "--setenv", "PATH", env["PUCK_WRAPPERS_SANDBOX_PATH"],
        "--setenv", "SSL_CERT_FILE", env["PUCK_WRAPPERS_CACERT"],
        "--", env["PUCK_WRAPPERS_BASH"], *args,
    ]
    os.execv(bwrap, argv)


def main():
    name = os.path.basename(sys.argv[0])
    args = sys.argv[1:]
    if not as_puck(name, args):
        return 1
    session_env()
    env = os.environ
    if name == "puck-shell":
        puck_shell(args)
    elif name == "puck-letta":
        letta = env["PUCK_WRAPPERS_LETTA"]
        os.execv(letta, [letta, *args])
    elif name == "porch-chat":
        porch = env["PUCK_WRAPPERS_PORCH"]
        os.execv(porch, [porch, *args])
    elif name == "slork-letta":
        ssh = env["PUCK_WRAPPERS_SSH"]
        remote = slork_remote(env["PUCK_WRAPPERS_SLORK_AGENT"], args)
        os.execv(ssh, [ssh, "-t", "-t", "micgao@pi", remote])
    return 1


if __name__ == "__main__":
    sys.exit(main())
