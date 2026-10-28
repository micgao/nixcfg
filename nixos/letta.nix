# See docs/features.md#letta
{ inputs, pkgs, ... }:
let
  package = inputs.llm-agents.packages.${pkgs.stdenv.hostPlatform.system}.letta-code;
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
