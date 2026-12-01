# A system unit so that starting at boot does not depend on lingering.
{
  config,
  pkgs,
  lib,
  ...
}:
let
  package = pkgs.letta-patched;
  puckHome = config.users.users.puck.home;

  # Git refuses repositories owned by another user unless listed. goodfellow-vault.git
  # is the retired mailbox, kept because old letters live in its history.
  puckGitConfig = pkgs.writeText "puck-gitconfig" ''
    [safe]
        directory = /srv/goodfellow/repos/*
        directory = /srv/goodfellow/nova-house
        directory = /srv/goodfellow/goodfellow-vault.git
  '';

  # The pre-cutover token path: only the masked letta-server unit still
  # mints and reads it (rollback image). The live server reads the sops
  # token via household.appServer.tokenFile.
  appServerTokenFile = "${puckHome}/.config/letta-app-server/token";

in
{
  # Imported here, not from configuration.nix, so the household flag sits
  # beside the units it replaces. slork-door.nix rides the same chain because
  # configuration.nix is micgao-owned; move it there if the door ever stops
  # being household plumbing.
  imports = [
    ./letta-household.nix
    ./slork-door.nix
  ];

  # The household app server runs at micgao's seat (letta-household.nix).
  household.appServer.onMicgao = true;

  systemd.services.letta-server = {
    description = "Letta Code listener (letta server)";
    wantedBy = [ "multi-user.target" ];
    after = [ "network-online.target" ];
    wants = [ "network-online.target" ];
    path = [
      "/run/wrappers"
      "/run/current-system/sw"
      "${pkgs.coreutils}/bin"
      # Tools a turn execs by bare name; a system unit has no per-user profile.
      pkgs.ripgrep
      pkgs.jq
      pkgs.fd
      pkgs.nodejs
      pkgs.git
      pkgs.openssh
    ];
    # Without existing state the server would start on a fresh, empty ~/.letta.
    unitConfig.ConditionPathExists = "${puckHome}/.letta/settings.json";
    serviceConfig = {
      User = "puck";
      Group = "puck";
      # The home of User=. %h would be root's, the manager's home.
      WorkingDirectory = "~";
      # The port is fixed so puck-door can find the server. The token is required even on
      # loopback, which every local process and the sandbox share. Read once at start.
      ExecStartPre = "${lib.getExe pkgs.letta-token} ${appServerTokenFile} --dir-mode 700 --file-mode 600";
      ExecStart = "${lib.getExe package} server --backend local --listen ${config.household.appServer.url} --ws-auth capability-token --ws-token-file ${appServerTokenFile}";
      Restart = "always";
      RestartSec = 10;
    };
  };

  # Replaces puck's ~/.gitconfig for the server; /etc/gitconfig still applies.
  systemd.services.letta-server.environment.GIT_CONFIG_GLOBAL = toString puckGitConfig;
}
