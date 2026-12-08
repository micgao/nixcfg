{ pkgs, lib, ... }:
{
  systemd.user.services.wl-clip-persist = {
    description = "Clipboard persistence for Wayland";
    partOf = [ "graphical-session.target" ];
    after = [ "graphical-session.target" ];
    wantedBy = [ "graphical-session.target" ];
    serviceConfig = {
      ExecStart = "${lib.getExe pkgs.wl-clip-persist} --clipboard regular";
    };
  };
}
