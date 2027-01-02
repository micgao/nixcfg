{ config, pkgs, ... }:
let
  appServer = config.household.appServer;
  doorDir = "${appServer.home}/puck/puck-door";

  mkDoorJob =
    {
      name,
      script,
      description,
    }:
    {
      inherit description;
      after = [ "${appServer.unit}.service" ];
      requisite = [ "${appServer.unit}.service" ];
      unitConfig.ConditionPathExists = "${doorDir}/${script}";
      environment = {
        HOME = "${appServer.home}/puck";
        LETTA_LOCAL_BACKEND_DIR = "${appServer.home}/.letta/lc-local-backend";
        PUCK_URL = "${appServer.url}/ws";
        PUCK_TOKEN_FILE = appServer.doorTokenFile;
        PUCK_FLOCK = "${pkgs.util-linux}/bin/flock";
      };
      serviceConfig = {
        Type = "oneshot";
        User = "micgao";
        Group = "users";
        WorkingDirectory = doorDir;
        ExecStart = "${pkgs.nodejs}/bin/node ${doorDir}/${script} --once";
        SyslogIdentifier = name;
        TimeoutStartSec = "15min";
      };
    };

  mkTimer = unit: onCalendar: {
    description = "Schedule for ${unit}";
    wantedBy = [ "timers.target" ];
    timerConfig = {
      OnCalendar = onCalendar;
      Persistent = true;
      RandomizedDelaySec = 60;
      Unit = unit;
    };
  };
in
{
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
