# The household App Server (Puck's agent, Slork's room, porch, relay, door),
# running under User=micgao.
#
# Consumers (puck-door.nix, puck-client.nix) read url/unit/tokenFile from
# household.appServer, so one flag moves all of them together.
{
  config,
  pkgs,
  lib,
  ...
}:
let
  cfg = config.household.appServer;
  package = pkgs.letta-patched;

  # Git refuses repositories owned by another user unless listed.
  gitConfig = pkgs.writeText "household-gitconfig" ''
    [safe]
        directory = /srv/goodfellow/repos/*
        directory = /srv/goodfellow/nova-house
  '';

  # Same port as before, so nothing that dials 4610 (porch, door, Slork's
  # wrappers, the Pi relay's tunnel) needs a new URL.
  port = 4610;

  # Not micgao's ~/.letta: that is a different backend's state.
  dataHome = "/persist/letta-household";
in
{
  options.household.appServer = {

    unit = lib.mkOption {
      type = lib.types.str;
      readOnly = true;
      default = "letta-server-household";
      description = "systemd service (without .service) that serves the household backend.";
    };

    url = lib.mkOption {
      type = lib.types.str;
      readOnly = true;
      default = "ws://127.0.0.1:${toString port}";
      description = "Loopback websocket of the household App Server, without the /ws suffix.";
    };

    home = lib.mkOption {
      type = lib.types.str;
      readOnly = true;
      default = dataHome;
      description = "HOME of the server; its state is <home>/.letta.";
    };

    tokenFile = lib.mkOption {
      type = lib.types.str;
      readOnly = true;
      default = config.sops.secrets."letta-household/token".path;
      description = "Capability token every client of the household server presents.";
    };

    doorTokenFile = lib.mkOption {
      type = lib.types.str;
      readOnly = true;
      default = config.sops.secrets."letta-household/token-door".path;
      description = "The separate 0600 copy the door unit reads (sops secret letta-household/token-door).";
    };
  };

  config = {
    # Owner micgao, group goodfellow: house readers. The door client only
    # refuses WORLD-readable credentials (common.mjs readToken, mode & 0o007),
    # but it gets its own 0600 file below anyway.
    sops.secrets."letta-household/token" = {
      sopsFile = ../../secrets/letta-household.yaml;
      owner = "micgao";
      group = "goodfellow";
      mode = "0440";
    };

    # The same key, second file: sops-nix's documented way to hand one secret to two
    # principals with different rights. The door runs as micgao now; its client still
    # refuses a world-readable credential (common.mjs readToken: mode & 0o007).
    sops.secrets."letta-household/token-door" = {
      key = "letta-household/token";
      sopsFile = ../../secrets/letta-household.yaml;
      owner = "micgao";
      group = "users";
      mode = "0600";
    };

    # /persist is not wiped, so no persist entry. 0700: the agents' memory was
    # puck-only before and stays one-principal now.
    systemd.tmpfiles.rules = [ "d ${dataHome} 0700 micgao users -" ];

    systemd.services.letta-server-household = {
      description = "Letta Code listener, household backend (Puck, Slork) under micgao";
      wantedBy = [ "multi-user.target" ];
      after = [ "network-online.target" ];
      wants = [ "network-online.target" ];
      path = [
        "/run/wrappers"
        "/run/current-system/sw"
        "/etc/profiles/per-user/micgao"
        "${pkgs.coreutils}/bin"
        pkgs.ripgrep
        pkgs.jq
        pkgs.fd
        pkgs.nodejs
        pkgs.git
        pkgs.openssh
      ];
      # Refuses to start on an empty dir: the state must be copied in by hand first.
      unitConfig.ConditionPathExists = "${dataHome}/.letta/settings.json";
      environment = {
        HOME = dataHome;
        # safe.directory list for turns that touch other people's repos.
        GIT_CONFIG_GLOBAL = toString gitConfig;
      };
      serviceConfig = {
        User = "micgao";
        Group = "users";
        WorkingDirectory = dataHome;
        ExecStart = "${lib.getExe package} server --backend local --listen ${cfg.url} --ws-auth capability-token --ws-token-file ${cfg.tokenFile}";
        Restart = "always";
        RestartSec = 10;
      };
    };
  };
}
