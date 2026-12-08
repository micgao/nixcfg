# stoop-chat profiles for micgao, generated — not maintained by hand.
#
# stoop-chat reads ~/.config/stoop/<name>.env for the profile selected
# at launch (--profile, STOOP_PROFILE, or DEFAULT_PROFILE in
# ~/.config/stoop/config). One file per resident, each derived from the
# same bindings the server side reads, so a home or token move
# propagates. No wrappers: the raw stoop-chat package in puck.nix is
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

  stoopConfig = pkgs.writeText "stoop-config" ''
    DEFAULT_PROFILE=puck
  '';

  # Puck's state and registry are pinned at their per-profile paths, so
  # his resume target and created-thread list stay put across rebuilds.
  puckEnv = pkgs.writeText "stoop-puck-env" ''
    PUCK_APP_URL=${appServer.url}
    PUCK_TOKEN_FILE=${appServer.tokenFile}
    PUCK_CHAT_AGENT_ID=${config.household.puck.agentId}
    PUCK_PORCH_CONVERSATION_ID=${config.household.puck.porchConversationId}
    STOOP_CHAT_STATE=${micgaoHome}/.local/state/stoop-chat/puck/state.json
    STOOP_CHAT_REGISTRY=${micgaoHome}/.config/stoop-chat/puck/registry.json
  '';

  # Slork has no conversation pin: her profile opens her thread catalog.
  slorkEnv = pkgs.writeText "stoop-slork-env" ''
    PUCK_APP_URL=${appServer.url}
    PUCK_TOKEN_FILE=${config.sops.secrets."slork-door/token".path}
    PUCK_CHAT_AGENT_ID=${config.household.slork.agentId}
    STOOP_CHAT_STATE=${micgaoHome}/.local/state/stoop-chat/slork/state.json
    STOOP_CHAT_REGISTRY=${micgaoHome}/.config/stoop-chat/slork/registry.json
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
      description = "Puck's resident letta agent: the stoop puck profile's PUCK_CHAT_AGENT_ID.";
    };
    porchConversationId = lib.mkOption {
      type = lib.types.str;
      default = "local-conv-361";
      description = "The conversation the stoop puck profile attaches to (PUCK_PORCH_CONVERSATION_ID).";
    };
  };

  options.household.slork.agentId = lib.mkOption {
    type = lib.types.str;
    default = "agent-local-cb8ef97c-5104-4df5-a9cf-f3803d248c0d";
    description = "Slork's resident letta agent: the stoop slork profile's PUCK_CHAT_AGENT_ID. pkgs.slork-door carries its own copy for the door scripts.";
  };

  config = {
    homeLinks.micgao = {
      ".config/stoop/config" = toString stoopConfig;
      ".config/stoop/puck.env" = toString puckEnv;
      ".config/stoop/slork.env" = toString slorkEnv;
    };
  };
}
