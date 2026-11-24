# The succession trial's candidate App Servers, loopback only. One shared user: isolation
# lives in the trial's records (the succession repo's DESIGN.md), not in Unix accounts.
# Secrets are /etc/succession/<id>.env, 0600, written by hand and never in this tree.
{
  config,
  pkgs,
  lib,
  ...
}:
let
  cfg = config.services.succession-candidates;

  candidates = [
    {
      id = "m3";
      port = 4501;
    }
    {
      id = "m31";
      port = 4502;
    }
    {
      id = "spark";
      port = 4503;
    }
    {
      id = "neon";
      port = 4504;
    }
  ];
in
{
  options.services.succession-candidates.enable = lib.mkEnableOption "the succession trial candidate App Servers";

  config = lib.mkIf cfg.enable {
    users.users.succession = {
      isSystemUser = false;
      isNormalUser = true;
      home = "/var/lib/succession";
      createHome = true;
      group = "succession";
    };
    users.groups.succession = { };

    systemd.services = builtins.listToAttrs (
      map (
        { id, port }:
        {
          name = "succession-${id}";
          value = {
            description = "Succession trial candidate ${id} (App Server :${toString port})";
            wantedBy = [ "multi-user.target" ];
            after = [ "network-online.target" ];
            wants = [ "network-online.target" ];
            serviceConfig = {
              Type = "simple";
              User = "succession";
              Group = "succession";
              StateDirectory = "succession/${id}";
              WorkingDirectory = "/var/lib/succession/${id}";
              # The dash lets a candidate boot before its env file exists.
              EnvironmentFile = "-/etc/succession/${id}.env";
              ExecStart = lib.concatStringsSep " " [
                "${pkgs.letta-patched}/bin/letta"
                "server"
                "--backend"
                "local"
                "--listen"
                "ws://127.0.0.1:${toString port}"
                "--ws-auth"
                "capability-token"
                "--ws-token-file"
                "/var/lib/succession/${id}/app-server.token"
              ];
              # Unhardened so candidates match the Fly machines they are compared with.
              Restart = "on-failure";
              RestartSec = 5;
            };
            # Kept once made: the driver holds it. Must be the service-level preStart; systemd ignores
            # the key inside serviceConfig.
            preStart = ''
              if [ ! -s "/var/lib/succession/${id}/app-server.token" ]; then
                mkdir -p "/var/lib/succession/${id}"
                head -c 32 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' > "/var/lib/succession/${id}/app-server.token"
                chmod 600 "/var/lib/succession/${id}/app-server.token"
              fi
            '';
            environment = {
              LETTA_LOCAL_BACKEND_DIR = "/var/lib/succession/${id}/backend";
              # autoSwapOnQuotaLimit lives in candidate state, set by the repo's stage.mjs.
            };
          };
        }
      ) candidates
    );
  };
}
