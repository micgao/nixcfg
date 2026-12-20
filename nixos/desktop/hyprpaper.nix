{ pkgs, lib, ... }:
let
  config = pkgs.writeText "hyprpaper.conf" ''
    wallpaper {
        monitor = DP-3
        path = ${./shore-wallpaper.jpg}
        fit_mode = cover
    }
  '';
in
{
  systemd.user.services.hyprpaper = {
    description = "Hyprpaper wallpaper daemon";
    partOf = [ "graphical-session.target" ];
    after = [ "graphical-session.target" ];
    wantedBy = [ "graphical-session.target" ];
    serviceConfig = {
      ExecStart = "${lib.getExe pkgs.hyprpaper} -c ${config}";
    };
  };
}
