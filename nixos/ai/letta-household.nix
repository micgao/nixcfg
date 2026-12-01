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
  puckHome = config.users.users.puck.home;

  # Same port as before, so nothing that dials 4610 (porch, door, Slork's
  # wrappers, the Pi relay's tunnel) needs a new URL.
  port = 4610;

  # Not micgao's ~/.letta: that is a different backend's state.
  dataHome = "/persist/letta-household";
in
{
  options.household.appServer = {
    onMicgao = lib.mkEnableOption "the household App Server under User=micgao";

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

    doorTokenFile = lib.mkOption {
      type = lib.types.str;
      readOnly = true;
      default =
        if cfg.onMicgao then
          config.sops.secrets."letta-household/token-door".path
        else
          "${puckHome}/.config/letta-app-server/token";
      defaultText = lib.literalExpression ''the sops secret letta-household/token-door, or puck's own token file before the cutover'';
      description = ''The token puck-door reads: owner micgao, mode 0600; the door refuses a world-readable credential.'';
    };
  };

  config = lib.mkIf cfg.onMicgao {
    # The old pair (letta-server + the retired puck-listener). Both act on puck's
    # ~/.letta, which is now the frozen rollback copy; either running would fork
    # the state. The listener's declaration is gone from letta.nix; this stays.
    systemd.services.letta-server.enable = false;

    # Owner micgao, group goodfellow for the house's other readers. NOT usable by
    # puck-door: its client refuses any credential that group or other can read
    # (common.mjs readToken), so it gets its own 0600 file below.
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
