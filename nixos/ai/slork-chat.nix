# See docs/features.md#slork-chat
# The token is a sops secret (system/secrets.nix).
{
  config,
  inputs,
  lib,
  pkgs,
  ...
}:
let
  porch-chat = inputs.porch.packages.${pkgs.stdenv.hostPlatform.system}.porch-chat;
  stateDir = "/var/lib/slork-chat";

  slork-chat = pkgs.writeShellScriptBin "slork-chat" ''
    export PORCH_CHAT_ENV_FILE=/etc/slork-chat/env
    exec ${lib.getExe porch-chat} "$@"
  '';
in
{
  environment.systemPackages = [
    porch-chat
    slork-chat
  ];

  environment.etc."slork-chat/env".text = ''
    PUCK_APP_URL=ws://127.0.0.1:4611
    PUCK_TOKEN_FILE=${config.sops.secrets."slork-chat/token".path}
    PUCK_CHAT_AGENT_ID=agent-local-909e6e5d-bcf1-4d2e-ba83-b5ff5666f731
    PORCH_CHAT_STATE=${stateDir}/state.json
    PORCH_CHAT_REGISTRY=${stateDir}/registry.json
  '';

  systemd.tmpfiles.settings.slork-chat.${stateDir}.d = {
    mode = "0700";
    user = "micgao";
    inherit (config.users.users.micgao) group;
  };

  # The loopback tunnel this module consumes (127.0.0.1:4611) is NOT declared
  # here — and its state (Pi addresses, ports, key path) is not in this repo at
  # all (Michael, 2026-11-26: state out of nixcfg, period). It is Puck's lane:
  # the user unit puck-slork-tunnel.service, running as puck with his own key,
  # state in /persist/puck/.config/pi-door/tunnel.env.
}
