# Puck's background jobs: the hourly rounds, the serving probe, the weekly
# self-audit and the succession mirror push. The scripts live in Puck's live
# tree and are not managed here.
#
# The hand-written versions were systemd --user units of uid 1001. The seat
# cutover (2026-11-29) left puck with no session and no linger, so all four
# froze at ~14:00 that day and nothing said so for two days: no hourly mail
# check, no probe log, no mirror push. System units do not depend on anyone's
# session.
{ config, pkgs, ... }:
let
  appServer = config.household.appServer;

  # Since the cutover the live tree is the server's home, 0700 micgao, with
  # Puck's own files in puck/. The scripts take that as $HOME (~/.local/bin,
  # ~/.ssh, ~/probe-serving); %h would be root's home in a system unit.
  liveHome = "${appServer.home}/puck";
  # The agent state is one level up, not in liveHome.
  lettaDir = "${appServer.home}/.letta";
  # The door (puck-door.nix) still runs as puck from users.users.puck.home
  # (nixos/system/users.nix:45) with HOME=/persist/puck, so its ledger is not
  # under liveHome. Known cutover debt: rounds read liveHome's frozen
  # pre-cutover copy and called a live door dead. One line when the door moves.
  doorState = "${config.users.users.puck.home}/.local/state/puck-door";

  # micgao runs these, but the vault checkout is puck-owned. Replaces
  # micgao's ~/.gitconfig for these units only; /etc/gitconfig still applies.
  gitConfig = pkgs.writeText "puck-timers-gitconfig" ''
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
    }:
    {
      inherit description unitConfig;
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
        # The live tree's owner, the same seat as letta-server-household and
        # slork-heartbeat: puck cannot enter /persist/letta-household.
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
in
{
  assertions = [
    {
      assertion = appServer.onMicgao;
      message = "puck-timers.nix assumes the live tree under household.appServer.home (onMicgao = true).";
    }
  ];

  # probe-serving and puck-rounds read $HOME/.letta, but the agent state is
  # lettaDir, one level up. This link was hand-made on 2026-12-01: an
  # undeclared symlink two timers depended on. Relative, so it survives a move.
  systemd.tmpfiles.rules = [
    "L+ ${liveHome}/.letta - - - - ../.letta"
  ];

  # No Requisite on the app server, unlike the door: rounds and health exist
  # to report a dead server, so they must run when it is down.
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
    # Catches up a missed slot; needs /var/lib/systemd/timers persisted (ephemeral-root.nix).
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
    # Catches up a missed slot; needs /var/lib/systemd/timers persisted (ephemeral-root.nix).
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
    # Catches up a missed slot; needs /var/lib/systemd/timers persisted (ephemeral-root.nix).
    Persistent = true;
  };
}
