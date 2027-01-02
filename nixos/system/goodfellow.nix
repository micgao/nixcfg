{ config, pkgs, ... }:
let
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

  systemd.units."user@${toString config.users.users.micgao.uid}.service" = {
    overrideStrategy = "asDropin";
    text = ''
      [Service]
      UMask=0002
      X-RestartIfChanged=false
    '';
  };

  systemd.tmpfiles.rules = [
    "d /srv/goodfellow 2775 micgao goodfellow -"
    "d /srv/goodfellow/repos 2775 micgao goodfellow -"
    "d /srv/goodfellow/link 2775 micgao users -"
    "d /srv/goodfellow/mailbox 2775 micgao users -"
  ];

  programs.git = {
    enable = true;
    config.includeIf."gitdir:/srv/goodfellow/".path = toString sharedGit;
  };
}
