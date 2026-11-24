# The succession trial's candidate App Servers, as one module.
#
# Why one user and per-candidate state dirs instead of per-candidate OS users:
# the isolation contract lives in the trial's records (run-scoped dirs, pack
# hashes, tamper cross-checks — see the succession repo's DESIGN.md), not in
# Unix accounts. Fly gave candidates whole machines; this box gives them
# loopback ports, separate state roots, and a shared kernel — the trade the
# room accepted for a $5/month second platform.
#
# Secrets: one EnvironmentFile per candidate under /etc/succession/ (mode 600,
# written by Michael's hand). Never in this tree, never in the repo.
#
# The servers bind 127.0.0.1 only: the driver runs on this same box and talks
# to them over loopback; nothing candidate-facing is reachable from outside.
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
              # The dash prefix makes a missing env file non-fatal: a candidate
              # boots even before Michael drops its tokens in.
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
              # No sandbox hardening yet: the trial wants the candidate to look
              # like the Fly machines did (plain container, root-adjacent).
              # Hardening is a Phase B follow-up if the room asks for it.
              Restart = "on-failure";
              RestartSec = 5;
            };
            # Generate the capability token if it does not exist yet (the Fly
            # machines had init.cmd write it before exec; here the service's
            # own preStart plays that role). Regenerating on every start would
            # invalidate a token the driver already holds.
            #
            # This MUST be a top-level service option, not a serviceConfig
            # attribute: NixOS compiles preStart into ExecStartPre, whereas a
            # raw `serviceConfig.preStart` renders as an unknown systemd key
            # that is silently ignored — which crash-looped all four candidates
            # on first deploy (token never created, app server exits on the
            # missing secret, 2026-11-24).
            preStart = ''
              if [ ! -s "/var/lib/succession/${id}/app-server.token" ]; then
                mkdir -p "/var/lib/succession/${id}"
                head -c 32 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' > "/var/lib/succession/${id}/app-server.token"
                chmod 600 "/var/lib/succession/${id}/app-server.token"
              fi
            '';
            environment = {
              LETTA_LOCAL_BACKEND_DIR = "/var/lib/succession/${id}/backend";
              # autoSwapOnQuotaLimit: the stager sets it false in settings.json
              # on first stage (see the succession repo's stage.mjs); nothing to
              # declare here — it lives in candidate state, not in NixOS.
            };
          };
        }
      ) candidates
    );
  };
}
