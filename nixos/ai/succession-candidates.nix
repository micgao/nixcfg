# The succession trial's candidate App Servers, loopback only. One shared user: isolation
# lives in the trial's records (the succession repo's DESIGN.md), not in Unix accounts.
# Secrets are /etc/succession/<id>.env, 0600, written by hand and never in this tree.
#
# Run scopes: each server boots onto LETTA_LOCAL_BACKEND_DIR=<home>/<id>/current/backend,
# where `current` is a symlink to r/<opaque-id> that the apparatus's stager repoints
# before restarting the service (stage --platform ovh). Before any staging, preStart
# points it at an empty r/bootstrap scope so the servers boot clean. The MiniMax pair
# also get a per-candidate OpenRouter pin proxy (the apparatus's
# openrouter-pin-proxy.mjs, synced to /var/lib/succession/apparatus by the stager);
# the pin values below mirror the trial's locked D1 pin in the succession repo's
# apparatus/candidates.json.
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
      pin = {
        proxyPort = 4601;
        expectedModel = "minimax/minimax-m3-20260531";
        baseModelId = "minimax/minimax-m3";
      };
    }
    {
      id = "m31";
      port = 4502;
      pin = {
        proxyPort = 4602;
        expectedModel = "minimax/minimax-m3.1-flash-20261019";
        baseModelId = "minimax/minimax-m3.1-flash";
      };
    }
    {
      id = "spark";
      port = 4503;
      pin = null;
    }
    {
      id = "neon";
      port = 4504;
      pin = null;
    }
  ];

  # The packs call `send-letter` by name; the stager bundles the real script
  # to <state_dir>/bin/send-letter. This link package puts that path on the
  # service PATH without copying apparatus code into nixcfg.
  sendLetterLink =
    id:
    pkgs.runCommand "succession-send-letter-link-${id}" { } ''
      mkdir -p $out/bin
      ln -s /var/lib/succession/${id}/bin/send-letter $out/bin/send-letter
    '';

  candidateService =
    {
      id,
      port,
      pin,
    }:
    {
      name = "succession-${id}";
      value = {
        description = "Succession trial candidate ${id} (App Server :${toString port})";
        wantedBy = [ "multi-user.target" ];
        after = [
          "network-online.target"
        ]
        ++ lib.optional (pin != null) "succession-pinproxy-${id}.service";
        wants = [
          "network-online.target"
        ]
        ++ lib.optional (pin != null) "succession-pinproxy-${id}.service";
        # The bare NixOS service PATH has no git/node: letta's MemFS shells
        # out to git, and the candidate's tools expect a normal toolchain.
        path = [
          pkgs.git
          pkgs.nodejs_22
          pkgs.jq
          pkgs.ripgrep
          pkgs.fd
          (sendLetterLink id)
        ];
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
          mkdir -p "/var/lib/succession/${id}/r/bootstrap/backend" "/var/lib/succession/${id}/r/bootstrap/home" "/var/lib/succession/${id}/r/bootstrap/telemetry"
          if [ ! -e "/var/lib/succession/${id}/current" ]; then
            ln -s "r/bootstrap" "/var/lib/succession/${id}/current"
          fi
        '';
        environment = {
          LETTA_LOCAL_BACKEND_DIR = "/var/lib/succession/${id}/current/backend";
          LETTA_DISABLE_SESSION_PERSIST = "1";
          # autoSwapOnQuotaLimit lives in candidate state, set by the repo's stage.mjs.
        }
        // lib.optionalAttrs (pin != null) {
          OPENROUTER_BASE_URL = "http://127.0.0.1:${toString pin.proxyPort}/api/v1";
        };
      };
    };

  pinProxyService =
    { id, pin, ... }:
    {
      name = "succession-pinproxy-${id}";
      value = {
        description = "Succession OpenRouter pin proxy for ${id} (loopback :${toString pin.proxyPort})";
        wantedBy = [ "multi-user.target" ];
        after = [
          "network-online.target"
          "succession-${id}.service"
        ];
        wants = [ "network-online.target" ];
        # The proxy holds its telemetry file open; restarting the candidate must
        # restart the proxy so a new run's telemetry lands in the new run scope.
        partOf = [ "succession-${id}.service" ];
        # Inert until the stager syncs the apparatus onto the box.
        unitConfig.ConditionPathExists = "/var/lib/succession/apparatus/container/openrouter-pin-proxy.mjs";
        serviceConfig = {
          Type = "simple";
          User = "succession";
          Group = "succession";
          WorkingDirectory = "/var/lib/succession/${id}";
          ExecStart = "${pkgs.nodejs_22}/bin/node /var/lib/succession/apparatus/container/openrouter-pin-proxy.mjs";
          Restart = "always";
          RestartSec = 5;
        };
        environment = {
          PROXY_PORT = toString pin.proxyPort;
          PIN_ONLY = "parasail/fp8";
          PIN_QUANTIZATIONS = "fp8";
          PIN_EXPECTED_PROVIDER = "Parasail";
          PIN_EXPECTED_MODEL = pin.expectedModel;
          PIN_BASE_MODEL_ID = pin.baseModelId;
          PIN_TELEMETRY_LOG = "/var/lib/succession/${id}/current/telemetry/openrouter-pin-proxy.jsonl";
        };
      };
    };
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

    systemd.services =
      builtins.listToAttrs (map candidateService candidates)
      // builtins.listToAttrs (map pinProxyService (builtins.filter (c: c.pin != null) candidates));
  };
}
