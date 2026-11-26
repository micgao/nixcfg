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

  # Runs as puck with Puck's own household key, reaching the Pi's puck account
  # (docs/features.md#slork-chat). The tailnet address refuses puck by policy, so this uses
  # the LAN door to the Pi's OpenSSH, pinned to the same host key. Puck's user unit
  # puck-slork-tunnel.service binds the same port and is retired at switchover. The two
  # must not run concurrently.
  systemd.services.slork-tunnel = {
    description = "Loopback tunnel to Slork's App Server on the Pi";
    wantedBy = [ "multi-user.target" ];
    after = [ "network-online.target" ];
    wants = [ "network-online.target" ];
    serviceConfig = {
      User = "puck";
      ExecStart = "${lib.getExe pkgs.openssh} -N -o BatchMode=yes -o IdentitiesOnly=yes -o HostKeyAlias=100.96.39.105 -i /persist/puck/.ssh/puck_household_ed25519 -o ServerAliveInterval=30 -o ServerAliveCountMax=3 -o ExitOnForwardFailure=yes -L 127.0.0.1:4611:100.96.39.105:4610 puck@10.37.1.129";
      Restart = "on-failure";
      RestartSec = 10;
    };
  };
}
