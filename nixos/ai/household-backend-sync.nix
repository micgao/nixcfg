{
  lib,
  config,
  pkgs,
  ...
}:
let
  backendDir = "${config.household.appServer.home}/.letta/lc-local-backend";
  target = "slork@100.96.39.105:desktop-backend-snapshot/";
in
{
  config = {
    systemd.services.household-backend-sync = {
      description = "Household — snapshot the local Letta backend to the pi";
      after = [
        "network-online.target"
        "tailscaled.service"
      ];
      wants = [ "network-online.target" ];
      environment.HOME = config.household.appServer.home;
      path = [
        pkgs.rsync
        pkgs.openssh
      ];
      serviceConfig = {
        Type = "oneshot";
        User = "micgao";
        Group = "users";
        TimeoutStartSec = "30min";
      };
      script = ''
        rsync -a --stats \
          --exclude='secrets' \
          --exclude='providers/auth.json' \
          ${backendDir}/ ${target}
      '';
    };

    systemd.timers.household-backend-sync = {
      description = "Schedule for household-backend-sync.service";
      wantedBy = [ "timers.target" ];
      timerConfig = {
        OnCalendar = "*-*-* 07:00:00 UTC";
        Persistent = true;
        RandomizedDelaySec = 300;
        Unit = "household-backend-sync.service";
      };
    };
  };
}
