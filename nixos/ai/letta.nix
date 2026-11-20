# See docs/features.md#letta
#
# Runs as `puck` from 2026-11-07 (stage 2, docs/puck-container.md). A system
# service rather than a user service: a user service would need logind lingering
# to start at boot, and if lingering silently fails the server simply never runs.
{ pkgs, lib, ... }:
let
  package = pkgs.letta-patched;

  # Git refuses to operate on a repository owned by another user unless it is
  # listed as safe. The mailbox bare repo is owned by micgao and pushed to by
  # puck, so puck's git config needs it. Written as a file rather than with
  # `git config --global` so it survives a wiped / and is declared here.
  puckGitConfig = pkgs.writeText "puck-gitconfig" ''
    [safe]
        directory = /srv/goodfellow/goodfellow-vault.git
        directory = /home/puck/goodfellow-vault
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
      # The old user service inherited these from micgao's per-user profile.
      # A system unit under puck gets none of that, and these tools exist ONLY in
      # that profile, so every tool call using them would fail with "command not
      # found". Listed explicitly rather than relying on the profile.
      pkgs.ripgrep
      pkgs.jq
      pkgs.fd
      pkgs.nodejs
      pkgs.git
      pkgs.openssh
    ];
    # `nixos-rebuild switch` starts any unit wantedBy multi-user.target, so
    # declaring this also starts it. With Restart=always it would retry every 10s
    # throughout the migration, could create a fresh empty ~/.letta, and the
    # runbook's later verification would then pass against the wrong tree. This
    # condition makes the unit refuse to start until the state is actually in
    # place — remove it only if the state lives somewhere else.
    unitConfig.ConditionPathExists = "/home/puck/.letta/settings.json";
    serviceConfig = {
      User = "puck";
      Group = "puck";
      # "~" means the home of the user in User= (systemd.exec). NOT "%h": that is
      # the home of the user running the service *manager*, which under a system
      # unit is root, so %h would have started Puck in /root.
      WorkingDirectory = "~";
      # A fixed port (Slork's pattern on the Pi) so the puck-door timers
      # (nixos/ai/puck-door.nix) can find the App Server. It used to be
      # ephemeral, new on every start, and nothing read it back: `letta -p`
      # with the local backend runs in-process, and the server passes its own
      # URL in-process to the channel gateway it spawns. So pinning it breaks
      # no client. Loopback only: without --ws-auth the server accepts native
      # clients on loopback with no token (verified 2026-11-20).
      ExecStart = "${lib.getExe package} server --backend local --listen ws://127.0.0.1:4610";
      Restart = "always";
      RestartSec = 10;
    };
  };

  # Enables a user manager and /run/user/<uid> for puck at boot, which rootless
  # podman needs. Crucially this is the Nix option, not `loginctl enable-linger`:
  # that writes under /var/lib/systemd/linger, which this host wipes at boot.
  users.users.puck.linger = true;

  # safe.directory for the shared mailbox repo, set on the service rather than
  # in puck's ~/.gitconfig so it survives a wiped / and lives in Nix next to
  # everything else that would otherwise need remembering.
  systemd.services.letta-server.environment.GIT_CONFIG_GLOBAL = toString puckGitConfig;

  # Resident TUI session that owns the local cron scheduler lease. Since the
  # letta pkgs update of 2026-11-18 (0.34.67), no server process claims the
  # lease by itself: the scheduler runs only inside a live CLI/TUI session,
  # gated behind the `tui_cron` experiment in settings.json, and the lease is
  # released the moment the last session closes. Heartbeats then fire only
  # while someone has a console open — the same partial-firing pattern that
  # produced 59 fires over roughly 136 slots before the update. This service
  # is the resident session, mirroring the Pi's slork-listener.service: a TUI
  # under `script` so it has a pty, idle forever, whose tick loop owns the
  # lease and fires crons into their bound conversations. Two facts to keep
  # true:
  #   - `tui_cron: true` must stay under "experiments" in
  #     ~/.letta/settings.json; without it this session runs but claims
  #     nothing (verified 2026-11-20: with the flag off, a live TUI never
  #     claims; with it on, the lease is claimed within a minute and an
  #     overdue one-shot fired immediately).
  #   - Only ONE resident session may exist; interactive sessions are
  #     throwaways and coexist fine (same rule as the Pi).
  systemd.services.puck-listener = {
    description = "Puck — resident CLI listener (owns the local cron scheduler lease)";
    wantedBy = [ "multi-user.target" ];
    after = [ "letta-server.service" ];
    wants = [ "letta-server.service" ];
    environment = {
      TERM = "xterm-256color";
      # The TUI shells out to git for memory sync; the default service PATH
      # has no git, which left the resident session with "spawn git ENOENT".
      # Full system PATH, same shape the Pi's slork-listener inherits.
      PATH = lib.mkForce "/run/current-system/sw/bin";
      # Required for the TUI to get past its "Action Required" screen and
      # claim the scheduler lease: a systemd system unit for User=puck does
      # not set XDG_RUNTIME_DIR, and without it the resident TUI sat at the
      # dialog for 36+ minutes without ever claiming (verified 2026-11-20:
      # with these two vars a test TUI claims within a minute; without, it
      # never claims at all).
      XDG_RUNTIME_DIR = "/run/user/1000";
      DBUS_SESSION_BUS_ADDRESS = "unix:path=/run/user/1000/bus";
    };
    serviceConfig = {
      User = "puck";
      Group = "puck";
      WorkingDirectory = "/home/puck";
      ExecStart = "${pkgs.util-linux}/bin/script -qfc \"${lib.getExe package} --backend local --agent agent-local-6e7b9ce6-880b-44ef-81cd-4a08c93fdf6d\" /dev/null";
      Restart = "always";
      RestartSec = 15;
    };
  };
}
