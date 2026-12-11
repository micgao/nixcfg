# Slork's door: the clients Puck and a human at a terminal use to reach
# her room. The wrappers (slork-door, slork-talk) are pkgs.slork-door;
# this file installs them and schedules her heartbeat. Chatting with
# her is stoop-chat's job now (`stoop-chat --profile slork`, profile in
# stoop-client.nix). See docs/glue-law.md.
#
# The client body stays in /srv/goodfellow/repos/slork-door, named as a
# string, not copied: that directory is outside this flake, pure
# evaluation refuses absolute paths outside it, and talk.mjs imports
# its SDK by absolute /srv/... paths, so a store copy would still
# depend on that directory. The wrappers fail by name if the body is
# missing, and run `node talk.mjs` so no shebang pins node's path.
#
# The door token is the sops secret `slork-door/token` below, owned by
# micgao and readable by goodfellow. It must hold the same value as the
# household server's `letta-household/token` (letta-household.nix): if
# that one is rotated, re-encrypt this one too (`sops
# secrets/slork-door.yaml`), or both commands fail with an auth error.
# The token opens Puck's whole server, not only her room.
#
# Her agent id and the token path are set in
# pkgs/by-name/slork-door/package.nix; when her room moves, edit them
# there. (The door bodies default the server URL themselves.)
{ config, pkgs, ... }:
let
  appServer = config.household.appServer;
  # The prompt is her memory file, versioned in her memfs repo: edit it in a
  # live conversation, never here. Absent (or the projection not yet mounted
  # at early boot) and the beat is skipped, not failed.
  promptFile = "${appServer.home}/.letta/lc-local-backend/memfs/agent-local-cb8ef97c-5104-4df5-a9cf-f3803d248c0d/memory/heartbeat/prompt.md";
in
{
  config = {
    environment.systemPackages = [ pkgs.slork-door ];

    # The separate file lets the door token rotate independently of login passwords.
    sops.secrets."slork-door/token" = {
      sopsFile = ../../secrets/slork-door.yaml;
      owner = "micgao";
      group = "goodfellow";
      mode = "0440";
    };

    # Her heartbeat, since 2026-11-30 a systemd beat instead of a letta cron:
    # the cron dropped the 00:00 UTC fire in silence (fire_count frozen,
    # missed_count 0). The timer runs the installed wrapper under micgao,
    # whose backend her agent lives in and whose group membership reaches
    # the token. Persistent is the whole point: a machine that slept through
    # a slot catches up rather than losing the beat.
    systemd.services.slork-heartbeat = {
      description = "Slork — heartbeat knock: a fresh conversation holding her own prompt";
      after = [ "${config.household.appServer.unit}.service" ];
      requisite = [ "${config.household.appServer.unit}.service" ];
      unitConfig.ConditionPathExists = "${promptFile}";
      environment.HOME = appServer.home;
      # gawk on the unit PATH: `script` below strips the prompt's YAML
      # frontmatter with awk, and the service's default closure
      # (coreutils/findutils/grep/sed/systemd) does not carry gawk. Without this
      # line every fire dies: awk not found -> slork-talk empty message -> exit 2.
      path = [ pkgs.gawk ];
      serviceConfig = {
        Type = "oneshot";
        User = "micgao";
        Group = "users";
        # slork-talk gives the turn ten minutes; this is the wedge backstop.
        TimeoutStartSec = "15min";
      };
      # The wrapper named slork-talk runs the stdin-contract body script with
      # the declared token and agent. The awk strips the prompt file's YAML
      # frontmatter — memory metadata, not waking text. Exit 0 only on a
      # completed turn; failures show in `systemctl status
      # slork-heartbeat.service` and in the door's own line.
      script = ''
        awk 'c<2 { if ($0=="---") c++; next } 1' ${promptFile} | ${pkgs.slork-door}/bin/slork-talk
      '';
    };

    systemd.timers.slork-heartbeat = {
      description = "Schedule for slork-heartbeat.service";
      wantedBy = [ "timers.target" ];
      timerConfig = {
        # Three-hour UTC grid — the rhythm Michael set 2026-11-30.
        # The UTC suffix pins the grid: OnCalendar otherwise follows the
        # machine zone (Toronto here), which had the grid five hours off.
        OnCalendar = "*-*-* 00/3:00:00 UTC";
        Persistent = true;
        RandomizedDelaySec = 60;
        Unit = "slork-heartbeat.service";
      };
    };
  };
}
