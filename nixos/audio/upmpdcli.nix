{
  config,
  lib,
  pkgs,
  ...
}:
let
  # see docs/features.md#upnp-renderer
  upnpPort = 30802;
  upmpdcliConfig = pkgs.writeText "upmpdcli.conf" ''
    friendlyname = XDDD
    ohproductroom = XDDD
    upnpport = ${toString upnpPort}
    upnpav = 1
    openhome = 0
    mpdhost = 127.0.0.1
    mpdport = 6600
  '';
in
{
  environment.systemPackages = [ pkgs.upmpdcli ];

  systemd.user.services.upmpdcli = {
    description = "upmpdcli UPnP renderer for MPD";
    # wants = [ "mpd.socket" ];
    # after = [ "mpd.socket" ];
    wantedBy = [ "default.target" ];
    serviceConfig = {
      ExecStart = "${lib.getExe pkgs.upmpdcli} -c ${upmpdcliConfig}";
      Restart = "on-failure";
    };
  };

  # Wi-Fi only; "wl+" is an iptables wildcard for any wl* interface.
  networking.firewall.interfaces."wl+" = {
    allowedTCPPorts = [ upnpPort ];
    allowedUDPPorts = [ 1900 ];
  };
}
