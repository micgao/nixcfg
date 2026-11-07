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
      # puck's home is where the state lives; %h resolves to it under a system
      # service with User set.
      WorkingDirectory = "%h";
      ExecStart = "${package}/bin/letta server --backend local --channels telegram";
      Restart = "always";
      RestartSec = 10;
      # The state directory is 0700 and owned by puck, so no ProtectHome here.
      StateDirectory = "";
    };
  };
}
