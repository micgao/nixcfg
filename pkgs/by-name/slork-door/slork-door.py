"""Slork's door: slork-door and slork-talk.

One program, two names (dispatch on argv[0]): both run the door body
scripts in /srv/goodfellow/repos/slork-door with node, providing
SLORK_AGENT, SLORK_TOKEN_FILE and SLORK_TOKEN (read from the token
file when the caller did not provide it). Exit 127 when the body is
missing, 77 when the token cannot be read.

Chatting with her is not here any more: porch-chat reads her profile
from ~/.config/porch/slork.env (nixos/ai/porch-client.nix), so
`porch-chat --profile slork` replaces the old slork-chat wrapper.

Configuration arrives as SLORK_DOOR_* environment variables, set by
package.nix (makeWrapperArgs). The token itself is never in the store.
"""

import pwd
import os
import sys


def fail(name, lines, code):
    for line in lines:
        print(f"{name}: {line}", file=sys.stderr)
    return code


def door(name, script, args):
    if not os.access(script, os.R_OK):
        return fail(name, [
            f"no client at {script}",
            "  the body lives outside the repo;"
            " see pkgs/by-name/slork-door",
        ], 127)
    env = os.environ
    env.setdefault("SLORK_AGENT", env["SLORK_DOOR_AGENT"])
    env.setdefault("SLORK_TOKEN_FILE", env["SLORK_DOOR_TOKEN_FILE"])
    if not env.get("SLORK_TOKEN"):
        token_file = env["SLORK_TOKEN_FILE"]
        if not os.access(token_file, os.R_OK):
            return fail(name, [
                f"cannot read token {token_file}"
                f" as {pwd.getpwuid(os.geteuid()).pw_name}",
                "  expected the sops secret slork-door/token"
                " (0440 micgao:goodfellow)",
            ], 77)
        with open(token_file) as f:
            env["SLORK_TOKEN"] = f.read().rstrip("\n")
    node = env.get("SLORK_DOOR_NODE", "node")
    os.execvp(node, [node, script, *args])
    return 1


def main():
    # package.nix bakes the binary's name into SLORK_DOOR_NAME, because
    # argv[0] under makeWrapper is the hidden .<name>-wrapped
    # script's path, never the command name.
    # The argv[0] fallback covers running this file directly.
    name = os.environ.get("SLORK_DOOR_NAME")
    if not name:
        name = os.path.basename(sys.argv[0])
        if name.endswith("-wrapped"):
            name = name[1:-len("-wrapped")]
    args = sys.argv[1:]
    door_dir = os.environ.get(
        "SLORK_DOOR_DIR", "/srv/goodfellow/repos/slork-door")
    script = os.path.join(
        door_dir, "talk.mjs" if name == "slork-door"
        else "slork-talk.mjs")
    return door(name, script, args)


if __name__ == "__main__":
    sys.exit(main())
