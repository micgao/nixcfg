"""Back up the latest btrbk snapshots with rustic, then prune.

Usage: rustic-backup SNAPSHOTS_DIR NAME=PATH [NAME=PATH ...]

For each NAME=PATH, finds the newest entry named NAME.* directly
under SNAPSHOTS_DIR and runs `rustic backup --as-path PATH ENTRY`.
Exits 1 when a subvolume has no snapshot. Runs `rustic forget
--prune` at the end. Replaces the writeShellApplication generated
per-subvolume in nixos/storage/backup.nix.
"""

import os
import subprocess
import sys


def latest(snapshots, name):
    try:
        entries = sorted(
            e for e in os.listdir(snapshots)
            if e.startswith(name + "."))
    except FileNotFoundError:
        return None
    if not entries:
        return None
    return os.path.join(snapshots, entries[-1])


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    if len(argv) < 2:
        print("usage: rustic-backup SNAPSHOTS_DIR NAME=PATH ...",
              file=sys.stderr)
        return 2
    snapshots = argv[0]
    commands = []
    for pair in argv[1:]:
        name, _, path = pair.partition("=")
        snap = latest(snapshots, name)
        if snap is None:
            print(f"no btrbk snapshot of {path} in {snapshots}",
                  file=sys.stderr)
            return 1
        commands.append(["rustic", "backup", "--as-path", path, snap])
    commands.append(["rustic", "forget", "--prune"])
    for command in commands:
        result = subprocess.run(command)
        if result.returncode != 0:
            return result.returncode
    return 0


if __name__ == "__main__":
    sys.exit(main())
