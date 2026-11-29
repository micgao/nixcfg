# Juniper's scheduled turn and the entry points she keeps typing by hand.
#
# Modelled on ../search/letta-history-index.nix (store paths, an explicit `path`
# list, a `letta` resolved at wake time) and ../ai/puck-door.nix (system units,
# because on this host a user unit needs lingering and lingering is not free).
#
# ## Why this file exists
#
# Juniper's automation lived in `~/.config/systemd/user/` as three hand-written
# files and in two scripts under `~/.letta/search/`, both holding absolute paths.
# Measured on 2026-11-28, four days after she started keeping them:
#
# 1. `juniper-history.service` carried `OnFailure=` in `[Service]`. systemd
#    logged `17: Unknown key 'OnFailure' in section [Service], ignoring.` and
#    dropped the only thing that made a failed run reach her. The unit looked
#    healthy; the alert had been dead since the day it was written.
# 2. `juniper-history-alert.service` pointed at
#    `~/.letta/agents/agent-bf5ee559-…/memory/bin/`, the **pre-migration** agent's
#    tree. It still ran, because that checkout survives on disk as a stale copy —
#    so an alert can fire from memory that is no longer the live one. The two
#    trees were byte-identical at 17:2x and will not stay that way.
# 3. `juniper-chore.sh` hard-coded the same dead path in `MEMDIR`, so the nightly
#    question "is my committed memory replicated off this box?" was being asked of
#    a checkout nobody writes to.
# 4. Two canary units added during a test at 16:14 both declare
#    `OnFailure=juniper-history-alert.service`, which produced: `multiple trigger
#    source candidates for exit status propagation (juniper-history.service,
#    juniper-canary2.service), skipping.` The alert could no longer tell which job
#    failed. Leftover test units are load-bearing config.
#
# None of these four produced a red anything. That is the argument for declaring
# them: a NixOS `onFailure` option cannot land in the wrong section, a store path
# cannot go missing under `ExecStart`, and an agent id that moves needs one edit.
{
  config,
  lib,
  pkgs,
  inputs,
  ...
}:
let
  system = pkgs.stdenv.hostPlatform.system;
  user = "micgao";
  home = config.users.users.${user}.home;

  # Juniper runs as micgao, not as a uid of her own, so her home is his. The
  # consequence is that a system unit must set HOME by hand: %h in a system unit
  # is root's home (the note in ../ai/puck-door.nix).
  memDir = "${home}/.letta/lc-local-backend/memfs/${config.household.juniper.agentId}/memory";

  # Her search payload, next door to the house one. Not in the store: it writes
  # into ~/.cache/qmd, which is per-uid state, and its sources file is edited
  # between turns. Guarded by name below instead of assumed present.
  searchDir = "${home}/.letta/search";

  # Her refresh script runs this exporter. It is referenced as a repo file rather than
  # a store hash on purpose: Juniper's own copy of the path was
  # `/nix/store/4w0qv905…-letta-history-search/letta-history-export.py`, and two
  # `*-letta-history-search` paths are live in the store right now (measured 18:40), so a
  # hash written by hand is a countdown to "absent" with no ordering to recover the newest
  # by -- store mtimes are all 1970. A path into this repo resolves at build time to
  # whatever the deployed config contains, which is the same trick the `letta` wrapper
  # below is for, but needs no lookup because the file is already pinned to this checkout.
  historyExport = ../search/payload/letta-history-export.py;

  # Same reasoning as letta-history-index.nix: letta-code's store path changes on
  # every version bump, so pinning it here would freeze the unit on an old build.
  letta = pkgs.writeShellScriptBin "letta" ''
    for candidate in "${home}/.nix-profile/bin/letta" \
                     /run/current-system/sw/bin/letta \
                     /etc/profiles/per-user/${user}/bin/letta; do
      if [ -x "$candidate" ]; then exec "$candidate" "$@"; fi
    done
    echo "juniper: no letta on the profiles; a unit with no letta cannot wake her" >&2
    exit 127
  '';

  # The memory checkout is addressed by agent id, and an agent id changes when she
  # is rebuilt. Every reader of it therefore goes through this check, which names
  # the option that needs editing rather than exiting 2 on an empty result.
  needMem = ''
    if [ ! -d "${memDir}/bin" ]; then
      echo "juniper: no memory checkout at ${memDir}" >&2
      echo "  agent id moved? options.household.juniper.agentId is baked as:" >&2
      echo "  ${config.household.juniper.agentId}" >&2
      echo "  the live one is whatever owns ''${HOME}/.letta/lc-local-backend/memfs/*/memory" >&2
      echo "  Restore content first: nixos/ai/juniper.nix header, and reference/memory-recovery.md." >&2
      exit 2
    fi
  '';

  # Thin, PATH-visible. Script bodies stay in MemFS because they are procedural
  # memory that must travel with her identity; the wiring is what lives here.
  juniperCmd =
    { name, script }:
    pkgs.writeShellScriptBin name ''
      set -euo pipefail
      export HOME=${home}
      ${needMem}
      exec bash "${memDir}/bin/${script}" "$@"
    '';

  chores = pkgs.writeShellScriptBin "juniper-chores" ''
    set -uo pipefail
    export HOME=${home}
    status=0

    # Half 1: the searchable history. Reads its own sources file, which held the
    # pre-migration agent id until 2026-11-28; a stale id makes qmd export nothing
    # and still exit 0, so the presence of the payload is all this unit can assert.
    if [ -x ${searchDir}/juniper-refresh.sh ]; then
      bash ${searchDir}/juniper-refresh.sh || {
        echo "juniper-chores: HISTORY REFRESH FAILED" >&2
        status=1
      }
    else
      echo "juniper-chores: no ${searchDir}/juniper-refresh.sh — the search payload is gone, not idle" >&2
      status=1
    fi

    # Half 2: is committed memory actually replicated off this box? The script
    # splits its own verdict (DIRTY vs LAG vs DIVERGED) because those want
    # opposite remedies and a letter must not name the wrong one.
    ${needMem}
    bash "${memDir}/bin/memory-verify.sh" --quiet "${memDir}" || {
      echo "juniper-chores: MEMORY REPLICATION NOT VERIFIED — read the lines above" >&2
      status=1
    }

    exit $status
  '';
in
{
  options.household.juniper = {
    agentId = lib.mkOption {
      type = lib.types.str;
      default = "agent-local-c6dff8c3-c860-4912-85c1-8c0c22d23b1b";
      description = ''
        Letta agent id Juniper runs as on the local backend. The single place her
        paths are spelled. It changed once already (cloud agent-bf5ee559-… to this
        on 2026-11-28), which is what broke the alert unit and the chore silently.
      '';
    };
  };

  # A module that declares `options` must put the rest in an explicit `config`, or
  # NixOS refuses the whole file at eval: "unsupported attribute `environment`".
  config = {

  # Each unit below is a systemd *system* unit that runs as micgao, not a user
  # unit. Reason: this host wipes root at boot (../storage/ephemeral-root.nix) and
  # `/var/lib/systemd/linger` is not in its persist list, so a user unit's schedule
  # depends on `loginctl enable-linger` having been run by hand since the last
  # reboot. Puck's door is a system unit for the same reason.
  systemd.services.juniper-chores = {
    description = "Juniper: daily maintenance (history index + memory replication verify)";
    # [Unit] placement is this option, not a line in a hand-written file. The
    # alert is the subscription: a red unit cannot be inferred from absence.
    onFailure = [ "juniper-alert.service" ];
    # If the payload moves, fail the fire visibly instead of running nothing.
    unitConfig.ConditionPathExists = "${memDir}/bin/memory-verify.sh";
    serviceConfig = {
      Type = "oneshot";
      User = user;
      Group = "users";
      WorkingDirectory = home;
      ExecStart = "${chores}/bin/juniper-chores";
      # Half 1 scales with history depth: a fresh node per 500-row page, ~14 min.
      TimeoutStartSec = "1800";
      Nice = 19;
    };
    environment = {
      HOME = home;
      # What the scripts would otherwise have to hardcode.
      JUNIPER_MEMFS = memDir;
      JUNIPER_AGENT_ID = config.household.juniper.agentId;
      JUNIPER_HISTORY_EXPORT = "${historyExport}";
      # Which key answers for this repo when no agent is reachable. Measured
      # 2026-11-28 19:2x EST: `id_ed25519` maps to the account `micgao` but is
      # passphrase-protected, so it cannot sign headless (`env -i ... ssh -v` offers
      # it and GitHub answers `Permission denied (publickey)`); `id_juniper` is a
      # repo-scoped deploy key -- `ssh -T` reports `Hi micgao/juniper!` -- and has no
      # passphrase. There is no ~/.ssh/config, and ssh's default identity list does not
      # include id_juniper, so without this line the unit depends on whichever agent
      # socket happens to be inherited. Verification only reads, so a read-only deploy
      # key is enough here; pushes still happen from an attached session, under his key.
      GIT_SSH_COMMAND = "ssh -i ${home}/.ssh/id_juniper -o IdentitiesOnly=yes -o BatchMode=yes";
    };
    path = [
      pkgs.bash
      pkgs.coreutils
      pkgs.gnutar
      pkgs.gzip
      pkgs.jq
      pkgs.findutils
      pkgs.git
      pkgs.openssh
      # memory-verify.sh parses its push log with awk and its remote lines with sed and
      # grep. Declaring a `path` above *replaces* PATH rather than extending the system
      # profile, so a tool the script happens to use and this list does not name fails as
      # `command not found` inside a command substitution: at 19:01:57 the missing awk
      # emptied `remote_sha`, and the script then re-probed successfully and reported
      # "reachable, but has no refs/heads/main" -- a false LAG about my replication,
      # caused by an absent binary. An inventory of the three scripts' external calls is
      # what this list is for; keep it in step with them.
      pkgs.gawk
      pkgs.gnused
      pkgs.gnugrep
      pkgs.nodejs
      pkgs.python3
      letta
      inputs.llm-agents.packages.${system}.qmd
    ];
  };

  systemd.timers.juniper-chores = {
    description = "Juniper: daily 06:30 UTC pass for juniper-chores.service";
    wantedBy = [ "timers.target" ];
    timerConfig = {
      OnCalendar = "*-*-* 06:30:00 UTC";
      # Catch-up after a slot missed while the box was off. Needs
      # /var/lib/systemd/timers persisted, which ephemeral-root.nix does.
      Persistent = true;
      RandomizedDelaySec = "15min";
      Unit = "juniper-chores.service";
    };
  };

  # Writes a failure letter into her own inbox and reads the journal for the cause.
  # One trigger only: two units sharing this target produced the "multiple trigger
  # source candidates … skipping" refusal that lost the exit status.
  systemd.services.juniper-alert = {
    description = "Juniper: turn a failed scheduled turn into a letter she will read";
    unitConfig.ConditionPathExists = "${memDir}/bin/juniper-history-alert.sh";
    serviceConfig = {
      Type = "oneshot";
      User = user;
      Group = "users";
      WorkingDirectory = home;
      ExecStart = "${juniperCmd { name = "juniper-alert"; script = "juniper-history-alert.sh"; }}/bin/juniper-alert";
    };
    environment = {
      HOME = home;
      JUNIPER_MEMFS = memDir;
      # The script quotes the failed unit back from its journal, so the unit name is
      # passed in rather than remembered inside the script. Renaming a unit should not
      # silently turn the letter into an empty one.
      JUNIPER_ALERT_UNIT = "juniper-chores.service";
      # The script defaults to the USER journal. juniper-chores is a system unit, so
      # without this the letter quotes `-- No entries --` and reads like a job that never
      # ran, which is the failure this file already documented once. Measured 19:01:58:
      # the system journal holds the whole cause; the user journal holds nothing.
      JUNIPER_ALERT_SCOPE = "system";
      # A system unit running as micgao is not inside his manager: without these,
      # `journalctl --user` in the alert finds no user bus and the letter arrives
      # with no cause. Linger keeps the manager up (set below).
      XDG_RUNTIME_DIR = "/run/user/${toString config.users.users.${user}.uid}";
      DBUS_SESSION_BUS_ADDRESS = "unix:path=/run/user/${toString config.users.users.${user}.uid}/bus";
    };
    path = [
      pkgs.bash
      pkgs.coreutils
      pkgs.gnugrep
      pkgs.util-linux
      pkgs.systemd
    ];
  };

  # PATH, so she does not type a 60-character agent-id directory to check her own
  # backups. Each one resolves the checkout from this file or fails by name.
  environment.systemPackages = [
    (juniperCmd { name = "juniper-verify"; script = "memory-verify.sh"; })
    (juniperCmd { name = "juniper-snapshot"; script = "juniper-memory-snapshot.sh"; })
    (juniperCmd { name = "juniper-alert"; script = "juniper-history-alert.sh"; })
  ];

  # A stable name for a path that contains an agent id, so scripts and letters can
  # say ~/.juniper. Realised by user tmpfiles (nixos/modules/home-links.nix), which
  # means it is recreated at login rather than surviving as a hand-made symlink.
  homeLinks.${user}.".juniper" = memDir;

  # Her timers are system units now, so this is not what runs them. It is what runs
  # the *house* letta-history-index user unit (../search/letta-history-index.nix)
  # after a reboot, and until today it was set by hand: `loginctl enable-linger`,
  # done 20:03 on 2026-11-27, in a directory that ephemeral-root.nix does not persist.
  users.users.${user}.linger = true;

  };
}
