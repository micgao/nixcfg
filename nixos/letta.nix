# See docs/features.md#letta
{ pkgs, ... }:
let
  package = pkgs.letta-code;
in
{
  systemd.tmpfiles.rules = [ "L+ /bin/true - - - - ${pkgs.coreutils}/bin/true" ];

  systemd.user.services.letta-server = {
    description = "Letta Code listener (letta server)";
    wantedBy = [ "default.target" ];
    path = [
      "/run/wrappers"
      "/etc/profiles/per-user/micgao"
      "/run/current-system/sw"
      pkgs.bubblewrap
    ];
    unitConfig.ConditionUser = "micgao";
    serviceConfig = {
      ExecStart = "${package}/bin/letta server --backend local --channels telegram";
      WorkingDirectory = "%h";
      Restart = "always";
      RestartSec = 10;
    };
  };
}
