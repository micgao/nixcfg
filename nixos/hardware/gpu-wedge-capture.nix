# GPU wedge capture — at every boot, check whether the previous boot ended in
# the XDDD wedge family and, if so, land its full evidence in one file on
# /persist before anyone has to ask. The persistent journal already keeps the
# tail; this is the retrieval, which used to cost an agent a digging session
# per wedge (six since Oct 22 by Michael's and Nova's count, five journaled
# since 2026-11-29, all the GSP PMU-halt class of
# NVIDIA/open-gpu-kernel-modules#1307 — unrecoverable, hard power cycle only).
# Two triggers, either one fires:
#   - signature hits in the previous boot's kernel log (Xid / "PMU has halted"
#     / RC watchdog "GPU is probably locked");
#   - an unclean end (no shutdown/reboot target in the last lines) — the
#     silent 2026-12-02 18:12 wedge class that leaves no Xid at all.
# A clean reboot matches neither and costs one journalctl pass. A hard reset
# for non-GPU reasons also captures; one small file is the right price.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  captureDir = "/persist/letta-household/gpu-wedge-captures";
  firesFile = "/srv/goodfellow/mailbox/michael/from-puck-fires.md";

  script = pkgs.writeShellScript "gpu-wedge-capture" ''
    set -euo pipefail
    umask 002
    PATH=/run/current-system/sw/bin
    dir=${captureDir}
    mkdir -p "$dir"

    # First timestamp of the previous boot, ISO form — the capture's name.
    # awk consumes the whole stream: head/sed/exit would SIGPIPE journalctl
    # under pipefail and set -e would kill the pass (found by test 23:56).
    prev="$(journalctl -b -1 --no-pager -o short-iso 2>/dev/null | awk 'NR==1{print $1}')"
    [ -n "$prev" ] || exit 0
    out="$dir/wedge-$prev.log"
    [ -e "$out" ] && exit 0

    klog="$(journalctl -b -1 -k --no-pager 2>/dev/null || true)"
    tail_all="$(journalctl -b -1 --no-pager 2>/dev/null | tail -n 300 || true)"

    # grep -c reads to EOF — a match-count, never an early-close SIGPIPE. It
    # always yields a number, so the tests below need no default. (A bash
    # default would be eaten as Nix interpolation — found by test 23:57.)
    nhits="$(printf '%s\n' "$klog" | grep -cE 'Xid|PMU has halted|GPU is probably locked' || true)"
    nclean="$(printf '%s\n' "$tail_all" | grep -cE 'systemd-shutdown|Reached target (Reboot|Power-Off|Halt|Shutdown)' || true)"
    [ "$nhits" -gt 0 ] && wedged=yes || wedged=no
    [ "$nclean" -gt 0 ] && clean=yes || clean=no

    [ "$wedged" = yes ] || [ "$clean" = no ] || exit 0

    {
      echo "GPU wedge capture — previous boot $prev, taken $(date -Is)"
      echo "signature-hits: $wedged ($nhits hits) ; clean-shutdown-seen: $clean ($nclean hits)"
      echo "upstream class: NVIDIA/open-gpu-kernel-modules#1307 (GSP PMU halt at idle)"
      echo "=== previous boot, full kernel log ==="
      printf '%s\n' "$klog"
      echo "=== previous boot, last 300 lines, all units ==="
      printf '%s\n' "$tail_all"
      echo "=== core dumps on record ==="
      coredumpctl --no-pager list 2>/dev/null || true
    } > "$out"

    printf '\n- %s — GPU wedge evidence captured at boot from previous boot %s: `%s`\n' "$(date -Is)" "$prev" "$out" >> ${firesFile}
  '';
in
{
  systemd.services.gpu-wedge-capture = {
    description = "Capture previous-boot GPU wedge evidence at boot";
    after = [ "multi-user.target" ];
    wantedBy = [ "multi-user.target" ];
    serviceConfig = {
      Type = "oneshot";
      ExecStart = script;
      SyslogIdentifier = "gpu-wedge-capture";
      # The wedged-boot journal can be large; give the pass room, it only
      # ever runs once per boot.
      TimeoutStartSec = "5min";
    };
  };
}
