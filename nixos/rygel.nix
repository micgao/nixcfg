{ config, lib, pkgs, ... }:
let
  rygelPort = 30802;
  rygelConfig = pkgs.writeText "rygel.conf" ''
    [general]
    port=${toString rygelPort}
    enable-transcoding=false
    allow-upload=false
    allow-deletion=false

    [Playbin]
    enabled=true
    title=XDDD
  '';
  rygelPlugins = pkgs.runCommand "rygel-playbin-plugin" { } ''
    mkdir $out
    cp ${pkgs.rygel}/lib/rygel-*/plugins/{playbin.plugin,librygel-playbin.so} $out/
  '';
in
{
  environment.systemPackages = [ pkgs.rygel ];

  systemd.user.services.rygel = {
    description = "Rygel UPnP renderer";
    after = [ "pipewire.service" ];
    # wantedBy = [ "default.target" ];
    environment = {
      GST_PLUGIN_SYSTEM_PATH_1_0 = "${pkgs.pipewire}/lib/gstreamer-1.0";
      RYGEL_PLUGIN_PATH = rygelPlugins;
    };
    serviceConfig = {
      ExecStart = "${lib.getExe' pkgs.rygel "rygel"} --config ${rygelConfig}";
      Restart = "on-failure";
    };
  };

  networking.firewall = {
    allowedTCPPorts = [ rygelPort ];
    allowedUDPPorts = [ 1900 ];
  };
}
