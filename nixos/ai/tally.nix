{ config, pkgs, ... }:

let
  stateDir = "/var/lib/relay-xddd";
  etcdDataDir = "/var/lib/etcd-relay";

  relayService = {
    User = "relay";
    Group = "relay";
    Restart = "on-failure";
    RestartSec = 3;
    UMask = "0077";
  };
in
{
  users.users.relay = {
    isSystemUser = true;
    group = "relay";
    uid = 990;
    extraGroups = [ "goodfellow" ];
    home = stateDir;
    createHome = true;
    homeMode = "0700";
    description = "Tally household relay (XDDD spare, journal voter, Puck/Slork doors)";
  };
  users.groups.relay.gid = 990;

  environment.systemPackages = [ pkgs.tally ];

  persist.directories = [
    {
      path = stateDir;
      inherit (config.users.users.relay) uid;
      inherit (config.users.groups.relay) gid;
      mode = "0700";
    }
    {
      path = etcdDataDir;
      inherit (config.users.users.relay) uid;
      inherit (config.users.groups.relay) gid;
      mode = "0700";
    }
  ];

  networking.firewall.allowedTCPPorts = [
    2379
    2380
    8400
    8401
  ];

  systemd.services.relay-etcd = {
    description = "Tally journal voter (etcd)";
    after = [ "network.target" ];
    wantedBy = [ "multi-user.target" ];
    serviceConfig = relayService // {
      ExecStart = ''
        ${pkgs.etcd_3_5}/bin/etcd \
          --name xddd \
          --data-dir ${etcdDataDir} \
          --listen-peer-urls http://10.37.1.100:2380 \
          --listen-client-urls http://10.37.1.100:2379,http://127.0.0.1:2379 \
          --advertise-client-urls http://10.37.1.100:2379 \
          --initial-advertise-peer-urls http://10.37.1.100:2380 \
          --initial-cluster bogg=http://10.37.1.10:2380,bex=http://10.37.1.11:2380,xddd=http://10.37.1.100:2380 \
          --initial-cluster-token relay-journal-1 \
          --initial-cluster-state existing
      '';
    };
  };

  systemd.services.relay-app-spare = {
    description = "Tally designated spare (dormant writer)";
    after = [
      "network.target"
      "relay-etcd.service"
    ];
    wantedBy = [ "multi-user.target" ];
    serviceConfig = relayService // {
      WorkingDirectory = stateDir;
      ExecStart = "${pkgs.tally}/bin/relay-app serve --config ${stateDir}/spare/app.json";
    };
  };

  systemd.services.relay-broker = {
    description = "Tally production mailbox broker (Puck/Slork roots)";
    after = [ "network.target" ];
    wantedBy = [ "multi-user.target" ];
    serviceConfig = relayService // {
      WorkingDirectory = stateDir;
      ExecStart = "${pkgs.tally}/bin/relay-broker --config ${stateDir}/broker.json";
    };
  };

  systemd.services.relay-gate-puck = {
    description = "Tally production gate — Puck";
    after = [
      "network.target"
      "relay-broker.service"
    ];
    wantedBy = [ "multi-user.target" ];
    path = [
      pkgs.tally
      pkgs.household-cli
    ];
    serviceConfig = relayService // {
      WorkingDirectory = "${stateDir}/gates/Puck";
      ExecStart = "${pkgs.tally}/bin/relay-gate --config ${stateDir}/gates/Puck/gate.json";
    };
  };

  systemd.services.relay-gate-slork = {
    description = "Tally production gate — Slork";
    after = [
      "network.target"
      "relay-broker.service"
    ];
    wantedBy = [ "multi-user.target" ];
    path = [
      pkgs.tally
      pkgs.household-cli
    ];
    serviceConfig = relayService // {
      WorkingDirectory = "${stateDir}/gates/Slork";
      ExecStart = "${pkgs.tally}/bin/relay-gate --config ${stateDir}/gates/Slork/gate.json";
    };
  };
}
