# Puck's scheduled turns, driven from outside the App Server: a systemd timer per
# job, each starting a oneshot that runs one turn through the Agent SDK door in
# /home/puck/puck-door (plain home dir, not managed here — same shape as the Pi's
# ~/slork-door). There is no crons.json entry and no ledger-of-due-tasks. Each
# job's turns land in ONE persistent conversation whose id the door keeps in
# ~/.local/state/puck-door/<job>-conversation-id; its ledger is <job>.jsonl
# beside it. See /home/puck/puck-door/README.md.
#
# The heartbeat is ADAPTIVE (2026-11-22): its timer is a 15-minute drumbeat, and
# the oneshot runs heartbeat-dispatch.mjs, which fires the real heartbeat only
# when the turn's own envelope (~/.local/state/puck-heartbeat/fires.jsonl, next_due
# in epoch seconds) says it is due. A turn that skips its bookkeeping falls back
# to a 3h gap; the dispatcher clamps any envelope to [30m, 12h] after the last
# fire. The door's fire lock stays the double-fire guard. The letters job keeps a
# plain daily calendar — the timer is still the whole schedule there.
#
# The old crons.json path (puck-listener.service, tui_cron, the Heartbeat/Letters
# cron tasks) was retired during the migration to this door; the crons.json store
# keeps only unrelated tasks (verified 2026-11-22).
{ pkgs, ... }:
let
  doorDir = "/home/puck/puck-door";

  # Fixed App Server port, pinned in letta.nix. The door reads it from PUCK_URL.
  appServerUrl = "ws://127.0.0.1:4610/ws";

  mkDoorJob =
    { script, description }:
    {
      description = description;
      # Requisite, not Wants. A fire must never START the App Server: if Michael
      # has stopped letta-server on purpose, the fire fails (visibly, in
      # `systemctl status` and the journal) instead of bringing it back. With
      # After=, the check waits for a pending letta-server start job, so the boot
      # catch-up is not refused just because the server's job is still queued.
      # letta-server is Type=simple: "active" does not mean "listening yet". The
      # door covers that gap itself with a bounded connect retry
      # (PUCK_CONNECT_ATTEMPTS × PUCK_CONNECT_RETRY_MS, 6 × 10 s). It retries only
      # before anything is sent. A turn is never retried.
      # A Requisite refusal happens before node runs, so it leaves no line in
      # the door's ledger. Look in the journal for those. NOTE (adaptive, 2026-11-22):
      # the heartbeat timer now ticks every 15 minutes, so a stopped letta-server
      # produces a refusal line every 15 minutes in the journal (was every 3h).
      # That is the "fail loudly" behavior kept on purpose; the ledger goes quiet
      # and puck-rounds' door-ledger staleness check raises the alarm on its own
      # schedule. The dispatcher is never reached, so no hot loop of real fires.
      after = [ "letta-server.service" ];
      requisite = [ "letta-server.service" ];
      # Refuse to start until the door is actually checked out, rather than
      # failing every fire with "Cannot find module".
      unitConfig.ConditionPathExists = "${doorDir}/${script}";
      environment = {
        HOME = "/home/puck";
        # Unused: the door is a pure websocket client and never opens the local
        # backend. It is kept because the spec asked for it.
        LETTA_LOCAL_BACKEND_DIR = "/home/puck/.letta/lc-local-backend";
        PUCK_URL = appServerUrl;
        # Named explicitly, so a missing token fails the fire loudly rather than
        # falling back to no auth. letta.nix creates it.
        PUCK_TOKEN_FILE = "/home/puck/.config/letta-app-server/token";
        # The flock(1) binary for the fire lock and the ledger lock. It is named
        # from the store, so it does not depend on whatever the system profile
        # happens to carry.
        PUCK_FLOCK = "${pkgs.util-linux}/bin/flock";
      };
      serviceConfig = {
        Type = "oneshot";
        User = "puck";
        Group = "puck";
        WorkingDirectory = doorDir;
        # The same node the App Server runs on (pkgs.nodejs is on its path).
        ExecStart = "${pkgs.nodejs}/bin/node ${doorDir}/${script} --once";
        # The backstop, only for a process that wedges. The door's own caps add
        # up to about 14 min in the worst case:
        #   connect, up to 6 attempts, each 10 s + a 3 s auth probe + 5 s close,
        #     with 10 s between attempts: about 160 s. An auth refusal stops
        #     at the first attempt;
        #   conversation setup, readiness included: 60 s (PUCK_SETUP_CAP_MS).
        #     This also bounds the second, confirming listing that a missing id
        #     needs before it counts as not-found;
        #   the turn: 10 min (PUCK_TURN_CAP_MS);
        #   then up to 5 s abort grace and 5 s close.
        # If both ledger-lock waits (recovery, then the final append, up to 30 s
        # each) also run to their limit, the total approaches 15 min. That margin
        # is thin, and it is accepted (FINDINGS-4). On SIGTERM from here, the door
        # writes a final "terminated" ledger line before it exits. Oneshot units
        # otherwise have no start timeout.
        TimeoutStartSec = "15min";
      };
    };

  mkTimer = onCalendar: unit: {
    description = "Schedule for ${unit}";
    wantedBy = [ "timers.target" ];
    timerConfig = {
      OnCalendar = onCalendar;
      # Catch up a fire missed while the machine was off. The crons.json path
      # never had this. It only works because /var/lib/systemd/timers is
      # persisted across the ephemeral root (nixos/storage/ephemeral-root.nix).
      # Without that, every boot looks like the first.
      Persistent = true;
      RandomizedDelaySec = 60;
      Unit = unit;
    };
  };
in
{
  # The heartbeat oneshot runs the DISPATCHER (script below), not the bare door:
  # it decides "due or not" from the envelope, then runs the heartbeat turn
  # in-process. TimeoutStartSec stays 15min — the dispatcher adds only a ledger
  # read to the door's ~14-min worst case.
  systemd.services.puck-heartbeat = mkDoorJob {
    script = "heartbeat-dispatch.mjs";
    description = "Puck — adaptive-interval heartbeat dispatch (fires the heartbeat when the envelope says it is due)";
  };
  # Same slots as the old cron `0 */3 * * *` (America/Toronto, the host zone).
  # Now a 15-minute drumbeat: the oneshot is the dispatcher, which reads the
  # turn's envelope and fires the heartbeat only when due (default 3h gap when
  # the envelope is missing — the house keeps beating even if a turn forgets
  # its bookkeeping). Persistent=true still catches up missed slots after
  # downtime: the next tick after boot fires if the envelope is absent or
  # overdue (a still-valid future promise and the night floor both defer it),
  # after up to RandomizedDelaySec of jitter. The 15-min TimeoutStartSec
  # margin over the door's ~14-min worst case stays as accepted in FINDINGS-4;
  # the dispatcher adds only file reads (milliseconds) to it.
  systemd.timers.puck-heartbeat = mkTimer "*-*-* *:00/15:00" "puck-heartbeat.service";

  systemd.services.puck-letters = mkDoorJob {
    script = "letters.mjs";
    description = "Puck — daily letters pass into the persistent letters thread";
  };
  # Same slot as the old cron `17 9 * * *`.
  systemd.timers.puck-letters = mkTimer "*-*-* 09:17:00" "puck-letters.service";
}
