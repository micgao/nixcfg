# Puck's heartbeat door: the adaptive-interval dispatcher and the daily letters
# pass. System units as micgao, so they need no login session. The scripts live
# in Puck's tree at ${appServer.home}/puck/puck-door and are not managed here.
{ config, pkgs, ... }:
let
  appServer = config.household.appServer;
  doorDir = "${appServer.home}/puck/puck-door";

  mkDoorJob =
    { name, script, description }:
    {
      inherit description;
      # Requisite, not Wants: a fire must fail rather than start a server that
      # was stopped on purpose; the refusal shows only in the journal. After=
      # covers boot ordering, and the door retries its connect because
      # "active" is not yet listening.
      after = [ "${appServer.unit}.service" ];
      requisite = [ "${appServer.unit}.service" ];
      # Skip the job until the door is checked out.
      unitConfig.ConditionPathExists = "${doorDir}/${script}";
      environment = {
        # %h would be root's home in a system unit.
        HOME = "${appServer.home}/puck";
        LETTA_LOCAL_BACKEND_DIR = "${appServer.home}/.letta/lc-local-backend";
        PUCK_URL = "${appServer.url}/ws";
        # Named so a missing token fails the fire instead of dropping auth: the
        # door refuses a credential that group or other can read.
        PUCK_TOKEN_FILE = appServer.doorTokenFile;
        # A store path, independent of the system profile.
        PUCK_FLOCK = "${pkgs.util-linux}/bin/flock";
      };
      serviceConfig = {
        Type = "oneshot";
        User = "micgao";
        Group = "users";
        WorkingDirectory = doorDir;
        # Node and flock are absolute paths; the door spawns nothing else, so no
        # unit PATH is declared. Same interpreter as the App Server.
        ExecStart = "${pkgs.nodejs}/bin/node ${doorDir}/${script} --once";
        SyslogIdentifier = name;
        # Backstop for a wedged process: the door's own caps total nearly 15 min.
        TimeoutStartSec = "15min";
      };
    };

  mkTimer = unit: onCalendar: {
    description = "Schedule for ${unit}";
    wantedBy = [ "timers.target" ];
    timerConfig = {
      inherit onCalendar;
      # Catches up a missed slot; needs /var/lib/systemd/timers persisted (ephemeral-root.nix).
      Persistent = true;
      RandomizedDelaySec = 60;
      Unit = unit;
    };
  };
in
{
  assertions = [
    {
      assertion = appServer.onMicgao;
      message = "puck-jobs.nix assumes the door under household.appServer.home (onMicgao = true).";
    }
  ];

  # The dispatcher decides whether a heartbeat is due; the timer is only its tick.
  systemd.services.puck-heartbeat = mkDoorJob {
    name = "puck-heartbeat";
    script = "heartbeat-dispatch.mjs";
    description = "Puck — adaptive-interval heartbeat dispatch (fires the heartbeat when the envelope says it is due)";
  };
  systemd.timers.puck-heartbeat = mkTimer "puck-heartbeat.service" "*-*-* *:00/15:00";

  systemd.services.puck-letters = mkDoorJob {
    name = "puck-letters";
    script = "letters.mjs";
    description = "Puck — daily letters pass into the persistent letters thread";
  };
  systemd.timers.puck-letters = mkTimer "puck-letters.service" "*-*-* 09:17:00";
}
