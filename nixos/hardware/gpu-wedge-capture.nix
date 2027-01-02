{ pkgs, ... }:
let
  captureDir = "/persist/letta-household/gpu-wedge-captures";
  firesFile = "/srv/goodfellow/mailbox/michael/from-puck-fires.md";
in
{
  systemd.services.gpu-wedge-capture = {
    description = "Capture previous-boot GPU wedge evidence at boot";
    after = [ "multi-user.target" ];
    wantedBy = [ "multi-user.target" ];
    serviceConfig = {
      Type = "oneshot";
      ExecStart = "${pkgs.gpu-wedge-capture}/bin/gpu-wedge-capture ${captureDir} ${firesFile}";
      SyslogIdentifier = "gpu-wedge-capture";
      TimeoutStartSec = "5min";
    };
  };
}
