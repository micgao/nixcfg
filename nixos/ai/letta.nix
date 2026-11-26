# See docs/features.md#letta
# A system unit so that starting at boot does not depend on lingering.
{
  config,
  pkgs,
  lib,
  ...
}:
let
  package = pkgs.letta-patched;
  puckRuntimeDir = "/run/user/${toString config.users.users.puck.uid}";
  puckHome = config.users.users.puck.home;

  # Git refuses repositories owned by another user unless listed. goodfellow-vault.git
  # is the retired mailbox, kept because old letters live in its history.
  puckGitConfig = pkgs.writeText "puck-gitconfig" ''
    [safe]
        directory = /srv/goodfellow/repos/*
        directory = /srv/goodfellow/nova-house
        directory = /srv/goodfellow/goodfellow-vault.git
  '';

  # Outside ~/.letta on purpose: puck-shell can read that directory and shares loopback.
  appServerTokenFile = "${puckHome}/.config/letta-app-server/token";

  # The house group (declared in nixos/system/users.nix, gid pinned). The
  # token is group-readable by it, which is what makes the generated
  # porch-chat client (nixos/ai/puck-client.nix) usable by any member,
  # under any username: no declaration names a user.
  tokenGroup = "goodfellow";
  appServerToken = pkgs.writeShellScript "letta-app-server-token" ''
    set -eu
    export PATH=${lib.makeBinPath [ pkgs.coreutils ]}
    umask 077
    dir=${builtins.dirOf appServerTokenFile}
    mkdir -p "$dir"
    # Traverse for the house group, no listing; puck keeps the rest.
    chgrp ${tokenGroup} "$dir"
    chmod 710 "$dir"
    if [ ! -s ${appServerTokenFile} ]; then
      tmp=$(mktemp "$dir/.token.XXXXXX")
      head -c 32 /dev/urandom | base64 | tr -d '\n=' > "$tmp"
      mv "$tmp" ${appServerTokenFile}
    fi
    chgrp ${tokenGroup} ${appServerTokenFile}
    chmod 640 ${appServerTokenFile}
  '';
in
{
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
      ExecStartPre = "${appServerToken}";
      ExecStart = "${lib.getExe package} server --backend local --listen ws://127.0.0.1:4610 --ws-auth capability-token --ws-token-file ${appServerTokenFile}";
      Restart = "always";
      RestartSec = 10;
    };
  };

  # Rootless podman needs /run/user/<uid>; `loginctl enable-linger` state is wiped at boot.
  users.users.puck.linger = true;

  # Replaces puck's ~/.gitconfig for the server; /etc/gitconfig still applies.
  systemd.services.letta-server.environment.GIT_CONFIG_GLOBAL = toString puckGitConfig;

  # Resident TUI. It was added to own the cron lease when the server did not claim it.
  # At 0.34.70 letta-server claims the lease (checked 2026-11-24), and the TUI fires
  # crons only when no live owner holds it, so this is a fallback. `tui_cron` in
  # ~/.letta/settings.json must stay on for that, and only one may be resident.
  systemd.services.puck-listener = {
    description = "Puck — resident CLI listener (fallback cron scheduler)";
    wantedBy = [ "multi-user.target" ];
    after = [ "letta-server.service" ];
    wants = [ "letta-server.service" ];
    environment = {
      TERM = "xterm-256color";
      # The TUI shells out to git, which the default unit PATH lacks.
      PATH = lib.mkForce "/run/current-system/sw/bin";
      # A system unit sets neither; without them the TUI never passes its start dialog.
      XDG_RUNTIME_DIR = puckRuntimeDir;
      DBUS_SESSION_BUS_ADDRESS = "unix:path=${puckRuntimeDir}/bus";
    };
    serviceConfig = {
      User = "puck";
      Group = "puck";
      WorkingDirectory = "~";
      ExecStart = "${pkgs.util-linux}/bin/script -qfc \"${lib.getExe package} --backend local --agent ${config.household.puck.agentId}\" /dev/null";
      Restart = "always";
      RestartSec = 15;
    };
  };
}
