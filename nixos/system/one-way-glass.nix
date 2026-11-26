# See docs/features.md#one-way-glass
{ pkgs, lib, ... }:
let
  root = "/persist/puck";
in
{
  systemd.services.one-way-glass = {
    description = "Give micgao read access to Puck's home";
    wantedBy = [ "multi-user.target" ];
    unitConfig.RequiresMountsFor = root;
    serviceConfig = {
      Type = "oneshot";
      User = "puck";
      Nice = 15;
      ExecStart = "${lib.getExe pkgs.one-way-glass} ${root}";
    };
  };
}
