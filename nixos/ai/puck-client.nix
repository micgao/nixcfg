# Michael's porch-chat environment, generated — not maintained by hand.
#
# porch-chat reads ~/.config/puck-chat/env in the RUNNER's home. A
# hand-written copy naming one user's paths leaves every other user with no
# usable config. Here the file is a store file derived from the same binding
# the server side reads, so a future home move propagates.
{
  config,
  pkgs,
  lib,
  ...
}:
let
  # From letta-household.nix. No /ws suffix: that is the door's PUCK_URL,
  # a different consumer of the same server.
  appServer = config.household.appServer;

  puckChatEnv = pkgs.writeText "puck-chat-env" ''
    PUCK_APP_URL=${appServer.url}
    PUCK_TOKEN_FILE=${appServer.tokenFile}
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
