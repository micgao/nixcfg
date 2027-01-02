{ lib, pkgs, ... }:
let
  user = "vps-pulse";
  home = "/var/lib/vps-pulse";
  out = "${home}/pulse.jsonl";
in
{
  users.users.${user} = {
    isSystemUser = true;
    group = user;
    inherit home;
    createHome = true;
    homeMode = "750";
  };
  users.groups.${user} = { };

  systemd.services.vps-pulse = {
    description = "Snapshot this box's health into ${out} (vps-pulse)";
    path = [
      pkgs.iproute2
      pkgs.systemd
    ];
    serviceConfig = {
      Type = "oneshot";
      User = user;
      Group = user;
      WorkingDirectory = home;
      ExecStart = "${lib.getExe pkgs.vps-pulse} --out ${out}";
    };
  };

  systemd.timers.vps-pulse = {
    description = "Run vps-pulse every 15 minutes";
    wantedBy = [ "timers.target" ];
    timerConfig = {
      OnCalendar = "*:0/15";
      Persistent = true;
    };
  };
}
