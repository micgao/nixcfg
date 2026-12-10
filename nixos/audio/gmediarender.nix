{
  config,
  lib,
  pkgs,
  ...
}:
let
  port = 49494;
  uuid = "3c5718db-3335-4b84-b77a-586ce69dc52a";
in
{
  environment.systemPackages = [ pkgs.gmrender-resurrect ];

  systemd.user.services.gmediarender = {
    description = "gmediarender UPnP renderer (PipeWire desktop audio)";
    wantedBy = [ "default.target" ];
    serviceConfig = {
      ExecStart = "${pkgs.gmrender-resurrect}/bin/gmediarender -f \"XDDD (PipeWire)\" --uuid ${uuid} --port ${toString port}";
      Restart = "on-failure";
    };
  };

  # Reachable on Wi-Fi interfaces only.
  networking.firewall.interfaces."wl+" = {
    allowedTCPPorts = [ port ];
    allowedUDPPorts = [ 1900 ];
  };
}
