# See docs/features.md#letta
#
# Runs as `puck` from 2026-11-07 (stage 2, docs/puck-container.md). A system
# service rather than a user service: a user service would need logind lingering
# to start at boot, and if lingering silently fails the server simply never runs.
{ pkgs, ... }:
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
      ExecStart = "${package}/bin/letta server --backend local --channels telegram";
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
}
