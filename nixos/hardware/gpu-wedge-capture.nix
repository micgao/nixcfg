# At boot, if the previous boot ended in a GPU wedge (NVIDIA Xid / "PMU has
# halted" / "GPU is probably locked" in its kernel log) or ended without a
# clean shutdown (some wedges leave no Xid), save its kernel log and journal
# tail to one file on /persist.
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
      # The wedged-boot journal can be large; give the pass room, it only
      # ever runs once per boot.
      TimeoutStartSec = "5min";
    };
  };
}
