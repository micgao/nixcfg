"""Slork's door: slork-door, slork-talk and slork-chat.

One program, three names (dispatch on argv[0]):

- slork-door / slork-talk run the door body scripts in
  /srv/goodfellow/repos/slork-door with node, providing SLORK_AGENT,
  SLORK_TOKEN_FILE and SLORK_TOKEN (read from the token file when the
  caller did not provide it). Exit 127 when the body is missing, 77
  when the token cannot be read.
- slork-chat runs porch-chat against her desktop room, with every
  PORCH_CHAT_*/PUCK_* key set from the declared defaults (a caller's
  own environment wins). Exit 77 when the token cannot be read.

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
    os.execvp("node", ["node", script, *args])
    return 1


def chat(name, args):
    env = os.environ
    state = os.path.join(
        env.get("XDG_STATE_HOME")
        or os.path.join(env["HOME"], ".local", "state"),
        "slork-chat")
    os.makedirs(state, exist_ok=True)
    env["PORCH_CHAT_ENV_FILE"] = "/dev/null"
    defaults = {
        "PUCK_APP_URL": env["SLORK_DOOR_URL"],
        "PUCK_TOKEN_FILE": env["SLORK_DOOR_TOKEN_FILE"],
        "PUCK_CHAT_AGENT_ID": env["SLORK_DOOR_AGENT"],
        "PORCH_CHAT_STATE": os.path.join(state, "state.json"),
        "PORCH_CHAT_REGISTRY": os.path.join(state, "registry.json"),
    }
    for key, value in defaults.items():
        if not env.get(key):
            env[key] = value
    token_file = env["PUCK_TOKEN_FILE"]
    if not os.access(token_file, os.R_OK):
        user = pwd.getpwuid(os.geteuid()).pw_name
        return fail(name, [
            f"cannot read token {token_file} as {user}",
            '  declared by sops.secrets."slork-door/token"'
            " in nixos/ai/slork-door.nix",
        ], 77)
    porch = env["SLORK_DOOR_PORCH_CHAT"]
    os.execv(porch, [porch, *args])
    return 1


def main():
    name = os.path.basename(sys.argv[0])
    args = sys.argv[1:]
    if name == "slork-chat":
        return chat(name, args)
    door_dir = os.environ.get(
        "SLORK_DOOR_DIR", "/srv/goodfellow/repos/slork-door")
    script = os.path.join(
        door_dir, "talk.mjs" if name == "slork-door"
        else "slork-talk.mjs")
    return door(name, script, args)


if __name__ == "__main__":
    sys.exit(main())
