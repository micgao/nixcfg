# Backups

Draft plan for `/home` and `/persist`, the only state on this machine that
cannot be rebuilt. `/nix` is rebuilt from the flake, and `/` is wiped on every
boot by design ([storage.md](storage.md)).

## Why two layers

The RAID0 pool has no redundancy: losing either Samsung loses `/home`, `/nix`
and `/persist` ([storage.md](storage.md#disk-layout)). So the first layer must
live on a different disk, and the SK Hynix is the only other one.

- **Snapshots on the SK Hynix (`btrbk`).** Hourly read-only snapshots, sent
  incrementally. Protects against deleted or damaged files and against losing
  a Samsung. Does not protect against losing the machine or the SK Hynix.
- **Offsite copy (`restic`), still to design.** Taken from the latest local
  snapshot. Protects against losing the machine. The target (external drive
  or bucket) is not chosen yet.

## Why the SK Hynix can hold snapshots

`wipe-root` deletes only the `root` subvolume on the SK Hynix. Other
subvolumes on that disk survive a boot ([storage.md](storage.md#the-ephemeral-root)),
so a `snapshots` subvolume there is safe. Its contents are not part of `/`,
so no `persist` entry is needed.

## Setup that cannot be done from the flake

These steps touch disks, so they are done by hand, not by `disko`:

1. Create the subvolume on the SK Hynix's top level:
   `sudo mount -o subvolid=5 /dev/disk/by-uuid/<SK-UUID> /mnt && sudo btrfs subvolume create /mnt/snapshots && sudo umount /mnt`
2. Check the size of what gets snapshotted, against the 256 GB disk:
   `sudo btrfs filesystem du -s /home /persist`
3. Put the real UUIDs into `nixos/backup.nix`, then `nixos-rebuild boot`.

## Open questions

- Does btrbk accept the `/mnt/btrfs-top` layout as written? Not checked
  against a running system.
- Caches (`~/.cache`, Nix eval caches) should live in their own subvolumes so
  they stay out of the snapshots. None exist yet.
- Which restic target: an external drive, or a bucket (and with which
  provider)?
- The original todo said to declare the `snapshots` subvolume in
  `disko-ephemeral.nix`, so a reinstall recreates it. The draft mounts it by
  UUID instead and expects it to be created by hand. Which do you want?
