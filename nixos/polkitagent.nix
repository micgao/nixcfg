{ pkgs, ... }:
{
  systemd.user.services.hyprpolkitagent = {
    description = "Hyprland Polkit Auth Agent";
    partOf = [ "graphical-session.target" ];
    after = [ "graphical-session.target" ];
    wantedBy = [ "graphical-session.target" ];
    serviceConfig = {
      ExecStart = "${pkgs.hyprpolkitagent}/libexec/hyprpolkitagent";
    };
  };
}
