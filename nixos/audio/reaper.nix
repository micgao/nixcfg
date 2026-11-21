# See docs/features.md#reaper-on-wayland
{ pkgs, ... }:
{
  systemd.user.services.reaper-colortheme = {
    description = "Install the dark SWELL colour theme for REAPER";
    wantedBy = [ "default.target" ];
    unitConfig.ConditionUser = "micgao";
    serviceConfig = {
      Type = "oneshot";
      ExecStart = "${pkgs.coreutils}/bin/install -Dm644 ${pkgs.swell-wayland.colorTheme} %E/REAPER/libSwell-user.colortheme";
    };
  };
}
