# Shared access to /srv/goodfellow. See docs/storage.md#shared-tree
{ config, pkgs, ... }:
let
  # setgid gives new files the group; only the umask gives it write.
  umask = ''
    if [ "$(id -un)" = micgao ]; then umask 002; fi
  '';

  sharedGit = pkgs.writeText "goodfellow-gitconfig" ''
    [core]
        sharedRepository = group
  '';
in
{
  environment.shellInit = umask;

  # User services and apps started through them never read a shell init file.
  # A raw drop-in, because systemd.services would also override the manager's PATH.
  # Restarting this unit would end the desktop session.
  systemd.units."user@${toString config.users.users.micgao.uid}.service" = {
    overrideStrategy = "asDropin";
    text = ''
      [Service]
      UMask=0002
      X-RestartIfChanged=false
    '';
  };

  # `d`, not `z`/`Z`: those refuse puck's directories inside micgao's, and Z would
  # make 0660 files such as muse-gadget/token world-readable.
  # link and mailbox stay in `users` because muse writes there and is not in goodfellow.
  systemd.tmpfiles.rules = [
    "d /srv/goodfellow 2775 micgao goodfellow -"
    "d /srv/goodfellow/repos 2775 micgao goodfellow -"
    "d /srv/goodfellow/link 2775 puck users -"
    "d /srv/goodfellow/mailbox 2775 puck users -"
  ];

  # Scoped by path so private repositories elsewhere keep the default.
  programs.git = {
    enable = true;
    config.includeIf."gitdir:/srv/goodfellow/".path = toString sharedGit;
  };
}
