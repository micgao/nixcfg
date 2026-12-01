# Puck's scheduled jobs, in one place: the two door passes (heartbeat dispatch,
# letters) and the four sweeps (rounds, probe, weekly health, succession mirror).
# The scripts live in Puck's tree and are not managed here.
#
# These were systemd --user units of uid 1001. The seat cutover (2026-11-29) left
# puck with no session and no linger, so all four sweeps froze at ~14:00 that day
# and nothing said so for two days: no hourly check, no probe log, no mirror push.
# System units do not depend on anyone's session. One shared UID (ruled
# 2026-11-26) means they run as micgao, and /persist/letta-household is 0700
# micgao, so uid 1001 could not even enter the tree the state now lives in.
{ config, pkgs, ... }:
let
  appServer = config.household.appServer;
  appServerUrl = "${appServer.url}/ws";

  # Puck's one tree: the server's home, 0700 micgao, with Puck's files in puck/.
  # The scripts take that as $HOME (~/.local/bin, ~/.ssh, ~/puck-door); %h would
  # be root's home in a system unit.
  liveHome = "${appServer.home}/puck";
  doorDir = "${liveHome}/puck-door";
  # The agent state is one level up, not in liveHome.
  lettaDir = "${appServer.home}/.letta";
  doorState = "${liveHome}/.local/state/puck-door";

  # micgao runs these, but some checkouts are puck-owned. Replaces micgao's
  # ~/.gitconfig for these units only; /etc/gitconfig still applies.
  gitConfig = pkgs.writeText "puck-jobs-gitconfig" ''
    [safe]
        directory = /srv/goodfellow/repos/*
        directory = /srv/goodfellow/goodfellow-vault.git
        directory = ${liveHome}/goodfellow-vault
        directory = ${lettaDir}/lc-local-backend/memfs/${config.household.puck.agentId}/memory
  '';

  mkJob =
    {
      name,
      description,
      exec,
      timeout,
      environment ? { },
      serviceConfig ? { },
      unitConfig ? { },
      after ? [ ],
      requisite ? [ ],
    }:
    {
      inherit description unitConfig after requisite;
      # Tools the scripts call by bare name. puck-rounds appends the system and
      # micgao profiles itself for its long tail (qmd and the rest).
      path = with pkgs; [
        bash
        coreutils
        findutils
        gawk
        gnugrep
        gnused
        jq
        curl
        git
        openssh
        procps
        util-linux
        hostname
      ];
      environment = {
        HOME = liveHome;
        GIT_CONFIG_GLOBAL = toString gitConfig;
      }
      // environment;
      serviceConfig = {
        Type = "oneshot";
        User = "micgao";
        Group = "users";
        WorkingDirectory = liveHome;
        # A store bash: the scripts' `#!/usr/bin/env bash` needs bash on PATH.
        ExecStart = "${pkgs.bash}/bin/bash ${exec}";
        SyslogIdentifier = name;
        # Oneshots have no start timeout by default; this is the wedge backstop.
        TimeoutStartSec = timeout;
      }
      // serviceConfig;
    };

  mkTimer = unit: timerConfig: {
    description = "Schedule for ${unit}";
    wantedBy = [ "timers.target" ];
    timerConfig = timerConfig // {
      Unit = unit;
    };
  };

  # A door pass: node, the same interpreter as the App Server, and it must not
  # start a server that was stopped on purpose. Requisite, not Wants — the
  # refusal shows only in the journal. After= covers boot ordering, and the door
  # retries its connect because "active" is not yet listening.
  mkDoorJob =
    { script, description }:
    mkJob {
      name = script;
      inherit description;
      exec = "${pkgs.nodejs}/bin/node ${doorDir}/${script} --once";
      # The door's own caps total nearly 15 min.
      timeout = "15min";
      after = [ "${appServer.unit}.service" ];
      requisite = [ "${appServer.unit}.service" ];
      # Skip the job until the door is checked out.
      unitConfig.ConditionPathExists = "${doorDir}/${script}";
      environment = {
        LETTA_LOCAL_BACKEND_DIR = "${lettaDir}/lc-local-backend";
        PUCK_URL = appServerUrl;
        # Named so a missing token fails the fire instead of dropping auth. The
        # door's own 0600 copy, not the group-readable one the server and porch
        # read: the door rejects a credential that group or other can read.
        PUCK_TOKEN_FILE = appServer.doorTokenFile;
        # A store path, independent of the system profile.
        PUCK_FLOCK = "${pkgs.util-linux}/bin/flock";
      };
      # Node runs directly, not through the bash wrapper mkJob assumes.
      serviceConfig.ExecStart = "${pkgs.nodejs}/bin/node ${doorDir}/${script} --once";
    };
in
{
  assertions = [
    {
      assertion = appServer.onMicgao;
      message = "puck-jobs.nix assumes the live tree under household.appServer.home (onMicgao = true).";
    }
  ];

  # probe-serving and puck-rounds read $HOME/.letta, but the agent state is
  # lettaDir, one level up. This link was hand-made on 2026-12-01: an undeclared
  # symlink two timers depended on. Relative, so it survives a move.
  systemd.tmpfiles.rules = [
    "L+ ${liveHome}/.letta - - - - ../.letta"
  ];

  # The dispatcher decides whether a heartbeat is due; the timer is only its tick.
  systemd.services.puck-heartbeat = mkDoorJob {
    script = "heartbeat-dispatch.mjs";
    description = "Puck — adaptive-interval heartbeat dispatch (fires the heartbeat when the envelope says it is due)";
  };
  systemd.timers.puck-heartbeat = mkTimer "puck-heartbeat.service" {
    OnCalendar = "*-*-* *:00/15:00";
    # Catches up a missed slot; needs /var/lib/systemd/timers persisted (ephemeral-root.nix).
    Persistent = true;
    RandomizedDelaySec = 60;
  };

  systemd.services.puck-letters = mkDoorJob {
    script = "letters.mjs";
    description = "Puck — daily letters pass into the persistent letters thread";
  };
  systemd.timers.puck-letters = mkTimer "puck-letters.service" {
    OnCalendar = "*-*-* 09:17:00";
    Persistent = true;
    RandomizedDelaySec = 60;
  };

  # No Requisite on the app server, unlike the door: rounds and health exist to
  # report a dead server, so they must run when it is down.
  systemd.services.puck-rounds = mkJob {
    name = "puck-rounds";
    description = "Puck's rounds — household sweep, log kept, search index refreshed if stale";
    exec = "${liveHome}/.local/bin/puck-rounds --refresh --quiet";
    # The index refresh alone may take 15 min.
    timeout = "20min";
    # The script's own override; its default looks under $HOME/.letta.
    environment.MEMORY_DIR = "${lettaDir}/lc-local-backend/memfs/${config.household.puck.agentId}/memory";
    # Where the door's heartbeat ledger lives (see doorState).
    environment.PUCK_DOOR_STATE = doorState;
    serviceConfig = {
      Nice = 15;
      IOSchedulingClass = "idle";
      # Exit 1 means the sweep found something: a finding, not a failed run.
      SuccessExitStatus = "0 1";
    };
  };
  systemd.timers.puck-rounds = mkTimer "puck-rounds.service" {
    OnCalendar = "hourly";
    Persistent = true;
    RandomizedDelaySec = "2min";
  };

  systemd.services.probe-serving = mkJob {
    name = "probe-serving";
    description = "Probe DeepSeek/GLM serving fingerprint (what backend is behind the model)";
    exec = "${liveHome}/probe-serving/probe.sh";
    timeout = "5min";
    # The script reads its keys from ~/.letta, which is not under liveHome
    # today. Assert, not Condition: a skipped probe would look like a quiet one.
    unitConfig.AssertPathExists = "${liveHome}/.letta/lc-local-backend/providers/auth.json";
  };
  # Monotonic: a missed sample is not worth catching up.
  systemd.timers.probe-serving = mkTimer "probe-serving.service" {
    OnBootSec = "2min";
    OnUnitActiveSec = "10min";
    AccuracySec = "30s";
  };

  systemd.services.puck-health = mkJob {
    name = "puck-health";
    description = "Puck's weekly healthcheck — self-audit via letta -p, verdict to Telegram";
    exec = "${liveHome}/.local/bin/puck-health";
    # letta -p is capped at 7 min by the script, then the relay send.
    timeout = "10min";
    # letta -p must open the live backend, not a fresh one under liveHome.
    environment.LETTA_CONFIG_DIR = lettaDir;
    serviceConfig.Nice = 15;
  };
  systemd.timers.puck-health = mkTimer "puck-health.service" {
    OnCalendar = "Sun *-*-* 10:00:00";
    Persistent = true;
    RandomizedDelaySec = "5min";
  };

  systemd.services.succession-sync = mkJob {
    name = "succession-sync";
    description = "Push the succession repo mirror to Slork's Pi";
    exec = "${liveHome}/bin/succession-sync.sh";
    timeout = "5min";
  };
  systemd.timers.succession-sync = mkTimer "succession-sync.service" {
    OnCalendar = "hourly";
    Persistent = true;
  };
}
