# DRAFT, not evaluated or built. See docs/backups.md.
# Step 1 of docs/todo.md: hourly read-only snapshots of /home and /persist,
# sent incrementally to a `snapshots` subvolume on the SK Hynix.
{
  # Top level of the RAID0 pool, so btrbk can see `home` and `persist` as
  # subvolumes. Fill the UUID from `sudo blkid` (any member of the pool).
  fileSystems."/mnt/btrfs-top" = {
    device = "/dev/disk/by-uuid/REPLACE-RAID0-UUID";
    fsType = "btrfs";
    # nofail: a missing SK Hynix subvolume must not drop the machine into
    # emergency mode at boot.
    options = [
      "subvolid=5"
      "noatime"
      "nofail"
    ];
  };

  # Backup target on the SK Hynix. Create the `snapshots` subvolume by hand
  # first (re-running disko would wipe `/`); see docs/backups.md.
  fileSystems."/mnt/backup-snapshots" = {
    device = "/dev/disk/by-uuid/REPLACE-SKHYNIX-UUID";
    fsType = "btrfs";
    options = [
      "subvol=snapshots"
      "noatime"
      "nofail"
    ];
  };

  services.btrbk.instances.home = {
    onCalendar = "hourly";
    settings = {
      snapshot_preserve_min = "2d";
      snapshot_preserve = "24h 14d";
      target_preserve_min = "no";
      target_preserve = "24h 14d";
      volume."/mnt/btrfs-top" = {
        snapshot_dir = "btrbk_snapshots";
        target = "/mnt/backup-snapshots";
        subvolume = {
          home = { };
          persist = { };
        };
      };
    };
  };
}
