# See docs/features.md#letta
#
# Runs as `puck` from 2026-11-07 (stage 2, docs/puck-container.md). A system
# service rather than a user service: a user service would need logind lingering
# to start at boot, and if lingering silently fails the server simply never runs.
{ pkgs, ... }:
let
  package = pkgs.letta-patched;
in
{
  systemd.services.letta-server = {
    description = "Letta Code listener (letta server)";
    wantedBy = [ "multi-user.target" ];
    after = [ "network-online.target" ];
    wants = [ "network-online.target" ];
    path = [
      "/run/wrappers"
      "/run/current-system/sw"
      "${pkgs.coreutils}/bin"
    ];
    serviceConfig = {
      User = "puck";
      Group = "puck";
      # "~" means the home of the user in User= (systemd.exec). NOT "%h": that is
      # the home of the user running the service *manager*, which under a system
      # unit is root, so %h would have started Puck in /root.
      WorkingDirectory = "~";
      ExecStart = "${package}/bin/letta server --backend local --channels telegram";
      Restart = "always";
      RestartSec = 10;
      # The state directory is 0700 and owned by puck, so no ProtectHome here.
      StateDirectory = "";
    };
  };
}
