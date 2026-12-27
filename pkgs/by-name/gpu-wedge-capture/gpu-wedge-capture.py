"""At boot, if the previous boot ended in a GPU wedge or without a clean
shutdown, save its kernel log and journal tail to one file on /persist.

Usage: gpu-wedge-capture CAPTURE_DIR FIRES_FILE
"""

import os
import re
import subprocess
import sys

WEDGE = re.compile(r"Xid|PMU has halted|GPU is probably locked")
CLEAN = re.compile(
    r"systemd-shutdown|Reached target (Reboot|Power-Off|Halt|Shutdown)"
)


def run(argv):
    return subprocess.run(
        argv,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
        errors="replace",
    )


def journal(argv):
    # `|| true` in the shell: an unreadable journal is an empty one.
    result = run(["journalctl", *argv])
    return result.returncode, result.stdout.rstrip("\n")


def main() -> int:
    if len(sys.argv) != 3:
        print(
            "usage: gpu-wedge-capture CAPTURE_DIR FIRES_FILE", file=sys.stderr
        )
        return 2
    capture_dir, fires_file = sys.argv[1], sys.argv[2]
    os.umask(0o002)
    os.makedirs(capture_dir, exist_ok=True)

    # First timestamp of the previous boot, ISO form — the capture's name.
    code, short = journal(["-b", "-1", "--no-pager", "-o", "short-iso"])
    if code != 0:
        return code
    fields = short.splitlines()[0].split() if short.splitlines() else []
    prev = fields[0] if fields else ""
    if not prev:
        return 0
    out = os.path.join(capture_dir, f"wedge-{prev}.log")
    if os.path.lexists(out):
        return 0

    # The kernel log and the last 300 lines of the whole previous boot.
    _, klog = journal(["-b", "-1", "-k", "--no-pager"])
    _, full = journal(["-b", "-1", "--no-pager"])
    tail_all = "\n".join(full.split("\n")[-300:]) if full else ""

    nhits = sum(1 for line in klog.split("\n") if WEDGE.search(line))
    nclean = sum(1 for line in tail_all.split("\n") if CLEAN.search(line))
    wedged = "yes" if nhits > 0 else "no"
    clean = "yes" if nclean > 0 else "no"
    if wedged == "no" and clean == "yes":
        return 0

    now = run(["date", "-Is"]).stdout.strip()
    coredumps = run(["coredumpctl", "--no-pager", "list"]).stdout
    with open(out, "w") as handle:
        handle.write(
            f"GPU wedge capture — previous boot {prev}, taken {now}\n"
        )
        handle.write(
            f"signature-hits: {wedged} ({nhits} hits) ; "
            f"clean-shutdown-seen: {clean} ({nclean} hits)\n"
        )
        handle.write(
            "upstream class: NVIDIA/open-gpu-kernel-modules#1307 "
            "(GSP PMU halt at idle)\n"
        )
        handle.write("=== previous boot, full kernel log ===\n")
        handle.write(klog + "\n")
        handle.write("=== previous boot, last 300 lines, all units ===\n")
        handle.write(tail_all + "\n")
        handle.write("=== core dumps on record ===\n")
        handle.write(coredumps)
    with open(fires_file, "a") as handle:
        handle.write(
            f"\n- {now} — GPU wedge evidence captured at boot from"
            f" previous boot {prev}: `{out}`\n"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
