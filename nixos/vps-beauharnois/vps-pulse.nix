# vps-pulse: a zero-dependency Node snapshot of this box (load, memory,
# disk, failed units, process table, listening sockets) appended to a
# JSONL log every 15 minutes.
#
# Provenance: a trial candidate built the original on 1 Dec 2026; it was
# never recovered, so the script in pkgs/by-name/vps-pulse is a clean-room
# recreation from the candidate's own description (2 Dec 2026). It ran as
# a hand-rolled systemd user unit until that unit's PATH lost node and it
# failed silently for hours. Declared here so the runtime comes from the
# store, the service returns on reboot, and the failure mode can't recur.
{
  config,
  lib,
  pkgs,
  ...
}:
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
    # The script shells out to exactly two tools: ss for listening
    # sockets and systemctl for failed units. Both are pinned here;
    # everything else it reads comes from /proc.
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
