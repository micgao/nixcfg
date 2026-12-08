# porch-chat profiles for micgao, generated — not maintained by hand.
#
# porch-chat reads ~/.config/porch/<name>.env for the profile selected
# at launch (--profile, PORCH_PROFILE, or DEFAULT_PROFILE in
# ~/.config/porch/config). One file per resident, each derived from the
# same bindings the server side reads, so a home or token move
# propagates. No wrappers: the raw porch-chat package in puck.nix is
# the only client, and these files are all it needs.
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
  micgaoHome = config.users.users.micgao.home;

  porchConfig = pkgs.writeText "porch-config" ''
    DEFAULT_PROFILE=puck
  '';

  # Puck's state and registry keep their legacy paths, so his resume
  # target and created-thread list survive the move from
  # ~/.config/puck-chat/env to the profile.
  puckEnv = pkgs.writeText "porch-puck-env" ''
    PUCK_APP_URL=${appServer.url}
    PUCK_TOKEN_FILE=${appServer.tokenFile}
    PUCK_CHAT_AGENT_ID=${config.household.puck.agentId}
    PUCK_PORCH_CONVERSATION_ID=${config.household.puck.porchConversationId}
    PORCH_CHAT_STATE=${micgaoHome}/.local/state/porch-chat/state.json
    PORCH_CHAT_REGISTRY=${micgaoHome}/.config/porch-chat/registry.json
  '';

  # Slork has no pin: her profile opens her thread catalog. Her state
  # and registry keep the paths the retired slork-chat wrapper used.
  slorkEnv = pkgs.writeText "porch-slork-env" ''
    PUCK_APP_URL=${appServer.url}
    PUCK_TOKEN_FILE=${config.sops.secrets."slork-door/token".path}
    PUCK_CHAT_AGENT_ID=${config.household.slork.agentId}
    PORCH_CHAT_STATE=${micgaoHome}/.local/state/slork-chat/state.json
    PORCH_CHAT_REGISTRY=${micgaoHome}/.local/state/slork-chat/registry.json
  '';
in
{
  imports = [ ../modules/home-links.nix ];

  # The residents' client-facing identifiers, declared once. Puck's
  # agent id had no declared home before this file's predecessor — it
  # lived as a literal in a retired listener's ExecStart — and his
  # conversation id existed only in the hand-written env file.
  options.household.puck = {
    agentId = lib.mkOption {
      type = lib.types.str;
      default = "agent-local-6e7b9ce6-880b-44ef-81cd-4a08c93fdf6d";
      description = "Puck's resident letta agent: the porch puck profile's PUCK_CHAT_AGENT_ID.";
    };
    porchConversationId = lib.mkOption {
      type = lib.types.str;
      default = "local-conv-361";
      description = "The conversation the porch puck profile attaches to (PUCK_PORCH_CONVERSATION_ID).";
    };
  };

  options.household.slork.agentId = lib.mkOption {
    type = lib.types.str;
    default = "agent-local-cb8ef97c-5104-4df5-a9cf-f3803d248c0d";
    description = "Slork's resident letta agent: the porch slork profile's PUCK_CHAT_AGENT_ID. pkgs.slork-door carries its own copy for the door scripts.";
  };

  config = {
    homeLinks.micgao = {
      ".config/porch/config" = toString porchConfig;
      ".config/porch/puck.env" = toString puckEnv;
      ".config/porch/slork.env" = toString slorkEnv;
    };
  };
}
