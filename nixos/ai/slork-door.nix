# Slork's door: the client Puck, Nova and a human at a terminal use to reach her room.
#
# Modelled on ./juniper.nix (an option for the one id that moves, thin
# writeShellScriptBin wrappers, PATH-visible names). Wiring only: the client body
# stays in /srv/goodfellow/slork-door, which this file names and does not copy.
#
# ## Why this file exists
#
# Until 2026-11-28 the door was hand-written files, and the copies drifted apart:
#
# 1. Three trees, no owner. `/persist/puck/slork-door` (desktop),
#    `/var/lib/slork/household-relay/agents` (Pi) and `/srv/goodfellow/slork-door`
#    (shared) each held a `talk.mjs`, and nothing said which one a caller ran.
#    The desktop copy still carries `talk.mjs.bak-20261128-narrow`.
# 2. Hand-pinned shebangs. Each `talk.mjs` starts with
#    `#!/nix/store/3kfmdqn711fq…-nodejs-24.22.2/bin/node`. That path still exists
#    today (checked 2026-11-28) and is a GC or a nodejs bump from gone, at which
#    point `./talk.mjs` fails as "no such file" for a door that looks fine. A hash
#    written by hand is a countdown to absent. The wrapper below runs
#    `node talk.mjs`, so the shebang is never read and node's store path is
#    computed by Nix at build time instead of pasted.
# 3. Her policy lived in a comment. From 2026-11-09 to 2026-11-28 her turns
#    went through the Pi-era narrow canUseTool: read-only tools plus one narrow
#    exception, git add/commit on her own memory dir (isMemoryCommit.mjs). Its
#    first version banned every shell metacharacter, so none of her real commits
#    got through, and the refusal said "read-only" when the actual cause was the
#    shape test. On 2026-11-28 ~22:00 EST Michael widened it to blanket allow
#    (`canUseTool: () => ({ behavior: "allow" })`) in both files. The only record
#    of that change of hands is comments in two scripts outside any repo.
# 4. Her room id is spelled three times in the scripts: the `SLORK_AGENT`
#    default in each, and the memory dir in talk.mjs. Every room move so far has
#    meant hunting for all of them.
#
# Not fixed here, and why the body is not a Nix path: `/srv/goodfellow/slork-door`
# is outside this flake, and pure evaluation refuses absolute paths outside it, so
# `historyExport`'s repo-path trick (./juniper.nix) does not apply until the
# scripts move into this repo. Copying them into the store would not help either:
# `talk.mjs` imports its SDK and isMemoryCommit.mjs by absolute `/srv/...` paths,
# so a store copy would still depend on that directory. The wrappers name the
# live files as strings and fail by name if they are missing. Moving the body into
# the repo is follow-up work.
#
# ## slork-chat: the porch session, for micgao
#
# Michael, 2026-11-28: "I'm the one person this needs to work for." The door
# token used to sit only in puck's home (`group::---`), so micgao could not open
# her room without sudo. It is now the sops secret `slork-door/token`, owned by
# micgao and readable by goodfellow, and both wrappers default to it.
#
# - The secret is a copy. letta.nix generates the 4610 server's token once, in
#   puck's home, and never rotates it. If that file is deleted and regenerated,
#   this copy goes stale and both commands fail with an auth error: re-encrypt it
#   (`sops secrets/slork-door.yaml`). The token opens Puck's whole server, not
#   only her room.
# - `slork-chat` was already on PATH from ./slork-chat.nix, aimed at her old Pi
#   room through the 4611 tunnel. system-path sets `ignoreCollisions`, so two
#   `bin/slork-chat` would resolve by list order with only a build warning. The
#   one here is `hiPrio` so her desktop room wins deterministically. The Pi-room
#   wrapper is shadowed, not removed, until ./slork-chat.nix is retired.
# - porch-chat reads process env before its env file, so the wrapper sets every
#   key and points `PORCH_CHAT_ENV_FILE` at /dev/null. Otherwise
#   ~/.config/puck-chat/env could point her session at Puck. The registry is set
#   too, because porch-chat's fallback seeds it from Puck Chat's ids.
# - The binary is the porch flake's `porch-chat-static` output, not the
#   `result-static` symlink in that checkout: the symlink is a GC root from
#   2026-11-22 that nothing updates.
{
  config,
  lib,
  pkgs,
  inputs,
  ...
}:
let
  cfg = config.household.slork;
  doorDir = "/srv/goodfellow/slork-door";

  # Interactive door: `slork-door "message"`, `slork-door --agent`.
  talk = "${doorDir}/talk.mjs";
  # Relay contract: message on stdin, reply on stdout. The Pi relay runs this
  # over tailnet ssh.
  relayTalk = "${doorDir}/slork-talk.mjs";

  # Node from Nix, not from a shebang. The SDK needs >=22.19.0.
  node = lib.getExe pkgs.nodejs;

  porchChat = "${
    inputs.porch.packages.${pkgs.stdenv.hostPlatform.system}.porch-chat-static
  }/bin/porch-chat";

  # Every key porch-chat reads, from the options. `:-` keeps a caller's own
  # override (process env wins in porch-chat too). State is per-uid in $HOME, so
  # the session survives reboots without a persist entry.
  slorkChat = lib.hiPrio (
    pkgs.writeShellScriptBin "slork-chat" ''
      set -eu
      state="''${XDG_STATE_HOME:-$HOME/.local/state}/slork-chat"
      mkdir -p "$state"
      export PORCH_CHAT_ENV_FILE=/dev/null
      export PUCK_APP_URL="''${PUCK_APP_URL:-${cfg.url}}"
      export PUCK_TOKEN_FILE="''${PUCK_TOKEN_FILE:-${cfg.tokenFile}}"
      export PUCK_CHAT_AGENT_ID="''${PUCK_CHAT_AGENT_ID:-${cfg.agentId}}"
      export PORCH_CHAT_STATE="''${PORCH_CHAT_STATE:-$state/state.json}"
      export PORCH_CHAT_REGISTRY="''${PORCH_CHAT_REGISTRY:-$state/registry.json}"
      if [ ! -r "$PUCK_TOKEN_FILE" ]; then
        echo "slork-chat: cannot read token $PUCK_TOKEN_FILE as $(id -un)" >&2
        echo "  declared by sops.secrets.\"slork-door/token\" in nixos/ai/slork-door.nix" >&2
        exit 77
      fi
      exec ${porchChat} "$@"
    ''
  );

  # Both scripts read SLORK_AGENT first, so the option wins over their own
  # hard-coded defaults. talk.mjs takes the token as a value (SLORK_TOKEN) and
  # slork-talk.mjs as a file (SLORK_TOKEN_FILE), so the wrapper provides both
  # from the one declared path. The token never appears in the store.
  doorCmd =
    { name, script }:
    pkgs.writeShellScriptBin name ''
      set -euo pipefail
      if [ ! -r "${script}" ]; then
        echo "${name}: no client at ${script}" >&2
        echo "  the body lives outside the repo; see nixos/ai/slork-door.nix header" >&2
        exit 127
      fi
      export SLORK_AGENT="''${SLORK_AGENT:-${cfg.agentId}}"
      export SLORK_TOKEN_FILE="''${SLORK_TOKEN_FILE:-${cfg.tokenFile}}"
      if [ -z "''${SLORK_TOKEN:-}" ]; then
        if [ ! -r "$SLORK_TOKEN_FILE" ]; then
          echo "${name}: cannot read token $SLORK_TOKEN_FILE as $(id -un)" >&2
          echo "  expected the sops secret slork-door/token (0440 micgao:goodfellow)" >&2
          exit 77
        fi
        SLORK_TOKEN="$(< "$SLORK_TOKEN_FILE")"
        export SLORK_TOKEN
      fi
      exec ${node} "${script}" "$@"
    '';
in
{
  options.household.slork = {
    agentId = lib.mkOption {
      type = lib.types.str;
      default = "agent-local-cb8ef97c-5104-4df5-a9cf-f3803d248c0d";
      description = ''
        Letta agent id of Slork's desktop room (grafted 2026-11-28). This is the
        one place her room id is spelled for the door. The wrappers pass it as
        SLORK_AGENT, which overrides the defaults hard-coded in talk.mjs and
        slork-talk.mjs. When her room moves, edit this, not the scripts.
      '';
    };

    tokenFile = lib.mkOption {
      type = lib.types.str;
      default = config.sops.secrets."slork-door/token".path;
      defaultText = lib.literalExpression ''config.sops.secrets."slork-door/token".path'';
      description = ''
        Token for the app server that hosts her room, used by slork-door,
        slork-talk and slork-chat. Referenced, never read at eval, so it stays
        out of the store. The default is readable by micgao without sudo.
      '';
    };

    url = lib.mkOption {
      type = lib.types.str;
      default = "ws://127.0.0.1:4610";
      description = ''
        App server hosting her desktop room (letta.nix's letta-server).
        porch-chat accepts loopback only.
      '';
    };
  };

  config = {
    environment.systemPackages = [
      (doorCmd {
        name = "slork-door";
        script = talk;
      })
      (doorCmd {
        name = "slork-talk";
        script = relayTalk;
      })
      slorkChat
    ];

    # One file of its own, like slork-chat/token, so editing it cannot touch the
    # login passwords. goodfellow so puck's door callers keep reading it.
    sops.secrets."slork-door/token" = {
      sopsFile = ../../secrets/slork-door.yaml;
      owner = "micgao";
      group = "goodfellow";
      mode = "0440";
    };
  };
}
