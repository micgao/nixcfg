{ config, pkgs, ... }:
let
  appServer = config.household.appServer;
  promptFile = "${appServer.home}/.letta/lc-local-backend/memfs/agent-local-cb8ef97c-5104-4df5-a9cf-f3803d248c0d/memory/heartbeat/prompt.md";
in
{
  config = {
    environment.systemPackages = [ pkgs.slork-door ];

    sops.secrets."slork-door/token" = {
      sopsFile = ../../secrets/slork-door.yaml;
      owner = "micgao";
      group = "goodfellow";
      mode = "0440";
    };

    systemd.services.slork-heartbeat = {
      description = "Slork — heartbeat knock: a fresh conversation holding her own prompt";
      after = [ "${config.household.appServer.unit}.service" ];
      requisite = [ "${config.household.appServer.unit}.service" ];
      unitConfig.ConditionPathExists = "${promptFile}";
      environment.HOME = appServer.home;
      path = [ pkgs.gawk ];
      serviceConfig = {
        Type = "oneshot";
        User = "micgao";
        Group = "users";
        TimeoutStartSec = "15min";
      };
      script = ''
        awk 'c<2 { if ($0=="---") c++; next } 1' ${promptFile} | ${pkgs.slork-door}/bin/slork-talk
      '';
    };

    systemd.timers.slork-heartbeat = {
      description = "Schedule for slork-heartbeat.service";
      wantedBy = [ "timers.target" ];
      timerConfig = {
        OnCalendar = "*-*-* 00/3:00:00 UTC";
        Persistent = true;
        RandomizedDelaySec = 60;
        Unit = "slork-heartbeat.service";
      };
    };
  };
}
