# Backups

`nixos/backup.nix`. What needs backing up is `/home` and `/persist`. `/` is
empty after every boot and `/nix` is rebuilt from the flake, so neither is
included.

There are two layers, because the RAID0 makes one dead Samsung lose all three
subvolumes ([storage.md](storage.md#disk-layout)):

1. **btrbk**: hourly read-only snapshots of `/home` and `/persist` in
   `/mnt/pool/snapshots`, on the RAID0 itself. They are cheap and restore in
   seconds, but they only help with deleted or broken files, not a dead disk.
2. **rustic**: copies the newest btrbk snapshot of each to a repository off
   the machine. Copying from a read-only snapshot means the backup is
   consistent even while files change.

`/mnt/pool` is the RAID0's top level (`subvolid=5`). btrbk needs its snapshot
directory on the same filesystem as the subvolumes, and putting it next to
them keeps snapshots out of `/home` and `/persist`. Snapshots keep file
modes, so the directory's `0755` exposes nothing `/home` doesn't.

## Why these tools

- **btrbk** over snapper: it handles plain subvolumes with a short config, and
  can later `send` the snapshots to another btrfs disk if wanted.
- **rustic** over restic: same repository format, so `restic` can read,
  check and restore anything rustic wrote. That takes away most of the risk
  of rustic being pre-1.0. rustic adds lock-free repository access, config
  profiles, and direct cloud backends. nixpkgs has no rustic module, so the
  service is written here.
- Not borg: it needs borg on the far side (SSH only), no plain object storage.
- Not a btrbk-only setup with `send` to a second disk: the SK Hynix (256 GB)
  may not hold `/home` and is meant to stay disposable, and a local disk
  isn't off-site.

## Schedule

Timer stamps in `/var/lib/systemd/timers` are wiped at boot, so
`Persistent=` can't catch up on missed runs. Instead rustic runs every four
hours, plus once an hour after boot. Each run is incremental, so running it
often is cheap.

## Excluded from rustic

Caches, Steam, the Trash, libvirt images (the Whonix VMs can be rebuilt) and
Ollama models (can be downloaded again). Any directory holding `CACHEDIR.TAG`
or `.nobackup` is skipped too, which is the easy way to exclude something
else. btrbk snapshots include everything, since they are on the same disk.

## Turning on rustic

rustic is off (`offsite = false` in `backup.nix`) until its secret exists,
because a key missing from `secrets.yaml` makes sops-nix fail every secret,
password hashes included.

1. `sops secrets/secrets.yaml` and add `rustic/env`, an environment file:

   ```sh
   RUSTIC_REPOSITORY=<backend>:<location>
   RUSTIC_PASSWORD=<long random password>
   # plus the backend's credentials, as RUSTIC_REPO_OPT_<OPTION>=…
   ```

   Keep `RUSTIC_PASSWORD` in the password manager as well. Without it the
   repository can't be read, and the copy in sops needs the machine key,
   which is itself only in `/persist`.
2. Set `offsite = true`, then `nixos-rebuild switch`.
3. Create the repository once: `sudo sh -c 'set -a; . /run/secrets/rustic/env; rustic init'`.
4. Run a backup now: `sudo systemctl start rustic-backup`, and follow it with
   `journalctl -fu rustic-backup`.

## Restoring

From a btrbk snapshot (a file or two):

```sh
sudo ls /mnt/pool/snapshots                      # home.<timestamp>, persist.<timestamp>
sudo cp -a /mnt/pool/snapshots/home.<ts>/micgao/<path> ~/<path>
```

From rustic (a dead disk). Load the environment as in step 3, then:

```sh
rustic snapshots
rustic restore latest:/home /home                # paths are /home and /persist, not the snapshot path
```

After reinstalling ([install.md](install.md)), restore `/persist` before the
first boot so the sops machine key and userborn's files are back.

A restore hasn't been tested yet ([todo.md](todo.md)).
