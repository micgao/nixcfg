{
  config,
  pkgs,
  lib,
  ...
}:
let
  cfg = config.household.appServer;
  package = pkgs.letta-patched;

  gitConfig = pkgs.writeText "household-gitconfig" ''
    [safe]
        directory = /srv/goodfellow/repos/*
  '';

  port = 4610;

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
    sops.secrets."letta-household/token" = {
      sopsFile = ../../secrets/letta-household.yaml;
      owner = "micgao";
      group = "goodfellow";
      mode = "0440";
    };

    sops.secrets."letta-household/token-door" = {
      key = "letta-household/token";
      sopsFile = ../../secrets/letta-household.yaml;
      owner = "micgao";
      group = "users";
      mode = "0600";
    };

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
      unitConfig.ConditionPathExists = "${dataHome}/.letta/settings.json";
      environment = {
        HOME = dataHome;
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
