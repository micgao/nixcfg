# The household App Server (Puck's agent, Slork's room, porch, relay, door),
# moved from User=puck to micgao's seat. Prepared, OFF by default: with
# `household.appServer.onMicgao = false` the system is unchanged. Cutover,
# tradeoffs and rollback: MIGRATION.md.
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
  puckHome = config.users.users.puck.home;

  # Same port as before, so nothing that dials 4610 (porch, door, Slork's
  # wrappers, the Pi relay's tunnel) needs a new URL.
  port = 4610;

  # Not micgao's ~/.letta: that is Juniper's live backend (letta-server-micgao).
  dataHome = "/persist/letta-household";
in
{
  options.household.appServer = {
    onMicgao = lib.mkEnableOption "the household App Server under User=micgao (see MIGRATION.md)";

    unit = lib.mkOption {
      type = lib.types.str;
      readOnly = true;
      default = if cfg.onMicgao then "letta-server-household" else "letta-server";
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
      default = if cfg.onMicgao then dataHome else puckHome;
      description = "HOME of the server; its state is <home>/.letta.";
    };

    tokenFile = lib.mkOption {
      type = lib.types.str;
      readOnly = true;
      default =
        if cfg.onMicgao then
          config.sops.secrets."letta-household/token".path
        else
          "${puckHome}/.config/letta-app-server/token";
      defaultText = lib.literalExpression ''"''${puck home}/.config/letta-app-server/token" or the sops secret letta-household/token'';
      description = "Capability token every client of the household server presents.";
    };
  };

  config = lib.mkIf cfg.onMicgao {
    # The old pair. Both act on puck's ~/.letta, which after cutover is the
    # frozen rollback copy; either running would fork the state.
    systemd.services.letta-server.enable = false;
    systemd.services.puck-listener.enable = false;

    # Owner micgao, group goodfellow so puck-door (User=puck) can read it.
    sops.secrets."letta-household/token" = {
      sopsFile = ../../secrets/letta-household.yaml;
      owner = "micgao";
      group = "goodfellow";
      mode = "0440";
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
      # Refuses to start on an empty dir: the data copy is a manual cutover step.
      unitConfig.ConditionPathExists = "${dataHome}/.letta/settings.json";
      environment = {
        HOME = dataHome;
        # The same safe.directory list puck's server used, taken from letta.nix.
        inherit (config.systemd.services.letta-server.environment) GIT_CONFIG_GLOBAL;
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
