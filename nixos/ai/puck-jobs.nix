# Puck's scheduled jobs: the door (heartbeat dispatch, letters) and the hourly
# rounds, which only reports on the search index; its companion, the
# letta-history-index timer (nixos/search), is the one refresher. System units as
# micgao, so they need no session. The scripts live in Puck's tree.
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
      inherit
        description
        unitConfig
        after
        requisite
        ;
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

  # puck-rounds reads $HOME/.letta, but the agent state is lettaDir, one level
  # up. Relative, so it survives a move.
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

  # No Requisite on the app server, unlike the door: rounds exists to report a
  # dead server, so it must run when it is down.
  systemd.services.puck-rounds = mkJob {
    name = "puck-rounds";
    description = "Puck's rounds — household sweep, log kept";
    exec = "${liveHome}/.local/bin/puck-rounds --quiet";
    timeout = "20min";
    # The script's own override; its default looks under $HOME/.letta.
    environment.MEMORY_DIR = "${lettaDir}/lc-local-backend/memfs/${config.household.puck.agentId}/memory";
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
}
