# Michael's porch-chat environment, generated — not maintained by hand.
#
# porch-chat reads ~/.config/puck-chat/env in the RUNNER's home. The only
# copy was a hand-written file in puck's home naming puck's paths (it still
# said /home/puck after the move to /persist/puck), so for anyone else the
# client had no usable config, and every route in was a workaround: env
# overrides, sudo -u puck, ACLs applied by hand. Here the file is a store
# file derived from the same binding the server side reads
# (config.users.users.puck.home, as in puck-door.nix and letta.nix),
# linked into micgao's home by home-links. A future home move propagates.
{
  config,
  pkgs,
  lib,
  ...
}:
let
  puckHome = config.users.users.puck.home;

  # Must match the port pinned in letta.nix. No /ws suffix: that is the
  # door's PUCK_URL, a different consumer of the same server.
  appServerUrl = "ws://127.0.0.1:4610";

  # The token path is letta.nix's appServerTokenFile, derived here from
  # the same home binding rather than copied. The token is puck-only
  # (0600), so this env is inert for micgao: the porch-chat on PATH is
  # puck.nix's asPuck wrapper, which reads puck's own env instead.
  puckChatEnv = pkgs.writeText "puck-chat-env" ''
    PUCK_APP_URL=${appServerUrl}
    PUCK_TOKEN_FILE=${puckHome}/.config/letta-app-server/token
    PUCK_CHAT_AGENT_ID=${config.household.puck.agentId}
    PUCK_PORCH_CONVERSATION_ID=${config.household.puck.porchConversationId}
  '';
in
{
  imports = [ ../modules/home-links.nix ];

  # Puck's client-facing identifiers, declared once. The agent id had no
  # declared home — it lived as a literal in letta.nix's puck-listener
  # ExecStart, which now reads it from here — and the conversation id
  # existed only in the hand-written env file.
  options.household.puck = {
    agentId = lib.mkOption {
      type = lib.types.str;
      default = "agent-local-6e7b9ce6-880b-44ef-81cd-4a08c93fdf6d";
      description = "Puck's resident letta agent: the listener's --agent and the client's PUCK_CHAT_AGENT_ID.";
    };
    porchConversationId = lib.mkOption {
      type = lib.types.str;
      default = "local-conv-361";
      description = "The conversation porch-chat attaches to (PUCK_PORCH_CONVERSATION_ID).";
    };
  };

  config = {
    # L+ replaces the hand-written file at this path, if one is there.
    homeLinks.micgao.".config/puck-chat/env" = toString puckChatEnv;
  };
}
