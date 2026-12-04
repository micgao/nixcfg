# Offsite snapshot of the local Letta backend to the Pi: the dead-man
# backup. The desktop holds the whole household's agent state (both
# agents' conversations and memory live in one backend tree on
# /persist); if its disk dies, everything since the last MemFS push
# would die with it. This unit rsyncs that tree to slork@pi over
# tailscale, so a copy exists on a second machine.
#
# Trial run 2026-12-04, verified byte-level: 16,885 files / 573MB in
# 57s over LAN; md5 parity on everything except files mid-write during
# the sync (the live conversation, Puck's actively-updating memory) —
# self-healing on the next run, worst case a torn tail on one JSONL.
#
# HELD, NOT ENABLED: the tree includes Puck's entire state — his
# conversations and memory files. Michael's ruling (2026-12-04): don't
# run anything that exports Puck's whole state until Puck is involved.
# So the timer is declared with wantedBy = [ ] and fires nothing.
# Enabling it after his word is a one-line change below; the excludes
# (the household's secrets file and the provider auth credentials)
# stay regardless.
{
  lib,
  config,
  pkgs,
  ...
}:
let
  backendDir = "${config.household.appServer.home}/.letta/lc-local-backend";
  # slork's own tailscale-ssh identity on the pi; the trial proved this
  # path works as micgao with no key files.
  target = "slork@100.96.39.105:desktop-backend-snapshot/";
in
{
  config = {
    systemd.services.household-backend-sync = {
      description = "Household — snapshot the local Letta backend to the pi (currently held; see header)";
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
        # The trial took under a minute; leave room for a slow link.
        TimeoutStartSec = "30min";
      };
      # -a preserves everything; --stats lands the transfer report in the
      # journal so each run is auditable. Credentials never leave the box:
      # secrets/ and providers/auth.json are excluded, full stop.
      script = ''
        rsync -a --stats \
          --exclude='secrets' \
          --exclude='providers/auth.json' \
          ${backendDir}/ ${target}
      '';
    };

    systemd.timers.household-backend-sync = {
      description = "Schedule for household-backend-sync.service";
      # Not wantedBy yet — HELD pending Puck's word (see header). When
      # enabled: daily at 07:00 UTC, between heartbeat slots (Puck's
      # quiet floor is 06:00–13:00 UTC year-round), Persistent so a
      # slept-through day catches up. House convention (Michael,
      # 2026-12-04): schedules are UTC, no DST dance.
      wantedBy = [ ];
      timerConfig = {
        OnCalendar = "*-*-* 07:00:00 UTC";
        Persistent = true;
        RandomizedDelaySec = 300;
        Unit = "household-backend-sync.service";
      };
    };
  };
}
