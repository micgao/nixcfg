# Puck's scheduled turns, driven from outside the App Server: a systemd timer per
# job, each starting a oneshot that runs one turn through the Agent SDK door in
# /home/puck/puck-door (plain home dir, not managed here — same shape as the Pi's
# ~/slork-door). The timer IS the schedule: there is no crons.json entry, no
# ledger-of-due-tasks, no watcher-of-watcher. Each job's turns land in ONE
# persistent conversation whose id the door keeps in
# ~/.local/state/puck-door/<job>-conversation-id; its ledger is <job>.jsonl
# beside it. See /home/puck/puck-door/README.md.
#
# Runs in parallel with the old crons.json path for now. Retiring that path
# (puck-listener.service, tui_cron, the Heartbeat/Letters cron tasks) is a
# separate, later change.
{ pkgs, ... }:
let
  doorDir = "/home/puck/puck-door";

  # Fixed App Server port, pinned in letta.nix. The door reads it from PUCK_URL.
  appServerUrl = "ws://127.0.0.1:4610/ws";

  mkDoorJob =
    { script, description }:
    {
      description = description;
      after = [ "letta-server.service" ];
      wants = [ "letta-server.service" ];
      # Refuse to start until the door is actually checked out, rather than
      # failing every fire with "Cannot find module".
      unitConfig.ConditionPathExists = "${doorDir}/${script}";
      environment = {
        HOME = "/home/puck";
        LETTA_LOCAL_BACKEND_DIR = "/home/puck/.letta/lc-local-backend";
        PUCK_URL = appServerUrl;
      };
      serviceConfig = {
        Type = "oneshot";
        User = "puck";
        Group = "puck";
        WorkingDirectory = doorDir;
        # The same node the App Server runs on (pkgs.nodejs is on its path).
        ExecStart = "${pkgs.nodejs}/bin/node ${doorDir}/${script} --once";
        # The door enforces its own 10-minute wall clock (PUCK_TURN_CAP_MS);
        # this is the backstop if the process itself wedges. Oneshot units
        # otherwise have no start timeout at all.
        TimeoutStartSec = "15min";
      };
    };

  mkTimer = onCalendar: unit: {
    wantedBy = [ "timers.target" ];
    timerConfig = {
      OnCalendar = onCalendar;
      # Catch up a fire missed while the machine was off — the property the
      # crons.json path never had.
      Persistent = true;
      RandomizedDelaySec = 60;
      Unit = unit;
    };
  };
in
{
  systemd.services.puck-heartbeat = mkDoorJob {
    script = "heartbeat.mjs";
    description = "Puck — one heartbeat turn into the persistent heartbeat thread";
  };
  # Same slots as the old cron `0 */3 * * *` (America/Toronto, the host zone).
  systemd.timers.puck-heartbeat = mkTimer "*-*-* 00/3:00:00" "puck-heartbeat.service";

  systemd.services.puck-letters = mkDoorJob {
    script = "letters.mjs";
    description = "Puck — daily letters pass into the persistent letters thread";
  };
  # Same slot as the old cron `17 9 * * *`.
  systemd.timers.puck-letters = mkTimer "*-*-* 09:17:00" "puck-letters.service";
}
