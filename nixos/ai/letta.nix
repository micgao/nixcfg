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

  # Michael's local backend - Juniper's seat. Same shape as puck's server: a
  # system unit so boot start does not depend on lingering, and so a resident
  # server holds the root's cron lease; without it Juniper's heartbeat crons
  # never fire. Port 4613: 4610 is puck's server, 4611 an ssh tunnel.
  micgaoHome = config.users.users.micgao.home;
  micgaoTokenFile = "${micgaoHome}/.config/letta-app-server-local/token";
  micgaoToken = pkgs.writeShellScript "letta-app-server-local-token" ''
    set -eu
    export PATH=${lib.makeBinPath [ pkgs.coreutils ]}
    umask 077
    dir=${builtins.dirOf micgaoTokenFile}
    mkdir -p "$dir"
    chmod 700 "$dir"
    if [ ! -s ${micgaoTokenFile} ]; then
      tmp=$(mktemp "$dir/.token.XXXXXX")
      head -c 32 /dev/urandom | base64 | tr -d '\n=' > "$tmp"
      mv "$tmp" ${micgaoTokenFile}
    fi
    chmod 600 ${micgaoTokenFile}
  '';

  # Outside ~/.letta on purpose: puck-shell can read that directory and shares loopback.
  appServerTokenFile = "${puckHome}/.config/letta-app-server/token";
  appServerToken = pkgs.writeShellScript "letta-app-server-token" ''
    set -eu
    export PATH=${lib.makeBinPath [ pkgs.coreutils ]}
    umask 077
    dir=${builtins.dirOf appServerTokenFile}
    mkdir -p "$dir"
    chmod 700 "$dir"
    if [ ! -s ${appServerTokenFile} ]; then
      tmp=$(mktemp "$dir/.token.XXXXXX")
      head -c 32 /dev/urandom | base64 | tr -d '\n=' > "$tmp"
      mv "$tmp" ${appServerTokenFile}
    fi
    chmod 600 ${appServerTokenFile}
  '';
in
{
  # Imported here, not from configuration.nix, so the household cutover is one
  # flag beside the units it replaces. See MIGRATION.md. slork-door.nix rides
  # the same chain because configuration.nix is micgao-owned; move it there if
  # the door ever stops being household plumbing.
  imports = [
    ./letta-household.nix
    ./slork-door.nix
  ];

  # Cutover flag (MIGRATION.md): the household app server moves to micgao's
  # seat. Set in the working tree for the pre-switch build; committed only
  # once the cutover is green.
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
      ExecStartPre = "${appServerToken}";
      ExecStart = "${lib.getExe package} server --backend local --listen ${config.household.appServer.url} --ws-auth capability-token --ws-token-file ${appServerTokenFile}";
      Restart = "always";
      RestartSec = 10;
    };
  };

  # Replaces puck's ~/.gitconfig for the server; /etc/gitconfig still applies.
  systemd.services.letta-server.environment.GIT_CONFIG_GLOBAL = toString puckGitConfig;

  systemd.services.letta-server-micgao = {
    description = "Letta Code listener for micgao's local backend (Juniper's seat)";
    # Wound down 2026-11-29 (Michael's ruling: house caps at three residents;
    # Juniper retired quietly, root frozen at ~/.letta/lc-local-backend). Kept
    # OFF so a rebuild cannot resurrect her server against the frozen root.
    # The bare-ExecStart note below records the design that ran here.
    enable = false;
    wantedBy = lib.mkForce [ ];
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
    # Without existing state the server would start on a fresh, empty ~/.letta.
    unitConfig.ConditionPathExists = "${micgaoHome}/.letta/settings.json";
    serviceConfig = {
      User = "micgao";
      Group = "users";
      WorkingDirectory = "~";
      ExecStartPre = "${micgaoToken}";
      # Bare, on purpose (Michael, 2026-11-29): the --listen/--ws-auth flags
      # were dropped deliberately — the server takes its socket from the
      # backend's own settings, not from the unit. Do NOT restore the explicit
      # 4613 line: I re-added it on 2026-11-29 from the committed form,
      # misreading a deliberate change for a cutover rider, and it was reverted
      # the same day. Under the bare form (02:29–13:01) nothing listened on
      # 4613; docs and clients that name 4613 predate this and may be stale.
      ExecStart = "${lib.getExe package} server --backend local";
      Restart = "always";
      RestartSec = 10;
    };
  };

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
