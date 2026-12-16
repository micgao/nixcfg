# Tally — the household correspondence relay: XDDD placement.
#
# Tally's writer lives on its own VM (bogg). XDDD hosts the pieces that
# must be on this machine: the designated spare (a dormant second writer),
# one of the three journal voters (etcd), and the doors for Puck and Slork
# (a mailbox broker plus one gate per resident).
#
# Everything here runs as the dedicated `relay` system user, never as
# micgao: the resident models' tools run as micgao, and the dormant spare
# and the journal replica must be inaccessible to them (design sections
# 1.3/1.5). Until this module was applied, the same binaries ran as micgao
# user services — a rehearsal placement, kept only so the build could
# proceed without a system switch.
#
# State lives in /var/lib/relay-xddd (spare ledger, broker and gate
# state, door credentials) and /var/lib/etcd-relay (the journal voter's
# data). Both are declared persistent below because this machine's root
# is ephemeral. Runtime config files and credentials are plain files
# inside those directories, owned by relay: they are never in the Nix
# store and never in git. The store holds only the binaries
# (pkgs.tally). Configs name the state paths, so the migration that
# populated the state directories rewrote them from the old home paths;
# see the migration report in the relay production tree.
{ config, pkgs, ... }:

let
  stateDir = "/var/lib/relay-xddd";
  etcdDataDir = "/var/lib/etcd-relay";

  # Service shape shared by every Tally unit: run as relay, restart on
  # failure with the same pacing the user units had, and create any
  # runtime files (sockets, sqlite journals) owner-only.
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
    # Pinned (not dynamically allocated) because the persistence
    # declarations below need relay's numeric ids at initrd time.
    uid = 990;
    # The mailbox broker stages letters into
    # /srv/goodfellow/relay/mailboxes/{Puck,Slork} (micgao:goodfellow,
    # 2775); without the goodfellow group the broker cannot write there
    # and both doors report UNDELIVERABLE (found 16 Dec 2026).
    extraGroups = [ "goodfellow" ];
    home = stateDir;
    createHome = true;
    homeMode = "0700";
    description = "Tally household relay (XDDD spare, journal voter, Puck/Slork doors)";
  };
  users.groups.relay.gid = 990;

  # relay-tool must sit beside household-letta in the system profile:
  # a resident's working turn invokes `relay-tool` by name.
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

  # LAN reachability for the journal and the spare's room. Observed
  # 16 Dec 2026, during the rehearsal placement: connections from bogg
  # and bex to this voter's client port (10.37.1.100:2379) timed out at
  # connect stage — a silent drop, not a refusal — while etcd listened
  # on that address; quorum held on bogg+bex with this voter isolated.
  # That was this firewall, and an earlier draft of this module opened
  # nothing, so the switch alone would not have fixed it. 2379/2380 are
  # the etcd client/peer ports; 8400/8401 are the spare's room/viewer
  # binds, which the doors and gadget bridges must reach if the spare
  # ever takes over as writer.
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
      # nixpkgs' etcd 3.5 line: the same minor version as the other two
      # voters (3.5.16 from the official tarball/Debian), so this member
      # rejoins the journal cluster without a version step.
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
    # The gate spawns household-letta by name, and the resident's turn
    # spawns relay-tool by name; pin both packages on the unit's PATH
    # instead of inheriting whatever the session had.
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
