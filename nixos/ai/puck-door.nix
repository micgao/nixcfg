# Puck's scheduled turns: one timer and oneshot per job, run by the scripts in
# ~puck/puck-door (not managed here).
{ config, pkgs, ... }:
let
  # Puck's one tree. Was ~puck/puck-door: the seat moved inside the App Server's home on
  # 2026-11-29, and that home is 0700 micgao, so uid 1001 cannot enter it — which is why the
  # door runs as micgao under the one-shared-UID ruling (2026-11-26) instead of User=puck.
  doorDir = "${appServer.home}/puck/puck-door";

  # Which server, and as whom, is decided in letta-household.nix.
  appServer = config.household.appServer;
  appServerUrl = "${appServer.url}/ws";

  mkDoorJob =
    { script, description }:
    {
      description = description;
      # Requisite, not Wants: a fire must fail rather than start a server that was stopped
      # on purpose. The refusal shows only in the journal. After= covers boot ordering, and
      # the door retries its connect because "active" is not yet listening.
      after = [ "${appServer.unit}.service" ];
      requisite = [ "${appServer.unit}.service" ];
      # Skip the job until the door is checked out.
      unitConfig.ConditionPathExists = "${doorDir}/${script}";
      environment = {
        HOME = "${appServer.home}/puck";
        # Unused by the door; kept because its spec asks for it.
        LETTA_LOCAL_BACKEND_DIR = "${appServer.home}/.letta/lc-local-backend";
        PUCK_URL = appServerUrl;
        # Named so a missing token fails the fire instead of dropping auth. This is the
        # door's own 0600 copy, not the group-readable one the server and porch read:
        # the door rejects a credential that group or other can read.
        PUCK_TOKEN_FILE = appServer.doorTokenFile;
        # A store path, independent of the system profile.
        PUCK_FLOCK = "${pkgs.util-linux}/bin/flock";
      };
      serviceConfig = {
        Type = "oneshot";
        User = "micgao";
        Group = "users";
        WorkingDirectory = doorDir;
        # The same node as the App Server.
        ExecStart = "${pkgs.nodejs}/bin/node ${doorDir}/${script} --once";
        # Backstop for a wedged process: the door's own caps total nearly 15 min, and
        # oneshots have no start timeout by default.
        TimeoutStartSec = "15min";
      };
    };

  mkTimer = onCalendar: unit: {
    description = "Schedule for ${unit}";
    wantedBy = [ "timers.target" ];
    timerConfig = {
      OnCalendar = onCalendar;
      # Catches up a missed slot; needs /var/lib/systemd/timers persisted (ephemeral-root.nix).
      Persistent = true;
      RandomizedDelaySec = 60;
      Unit = unit;
    };
  };
in
{
  # The dispatcher decides whether a heartbeat is due; the timer is only its tick.
  systemd.services.puck-heartbeat = mkDoorJob {
    script = "heartbeat-dispatch.mjs";
    description = "Puck — adaptive-interval heartbeat dispatch (fires the heartbeat when the envelope says it is due)";
  };
  systemd.timers.puck-heartbeat = mkTimer "*-*-* *:00/15:00" "puck-heartbeat.service";

  systemd.services.puck-letters = mkDoorJob {
    script = "letters.mjs";
    description = "Puck — daily letters pass into the persistent letters thread";
  };
  systemd.timers.puck-letters = mkTimer "*-*-* 09:17:00" "puck-letters.service";
}
