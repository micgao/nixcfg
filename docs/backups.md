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
them keeps snapshots out of `/home` and `/persist`. The btrbk service
creates the directory itself (btrbk won't), so it exists on the first run
after a switch, not only after a reboot.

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

The two `stat failed NotFound … path=config` warnings on `rustic init` are
normal: it is checking that no repository exists yet.

`offsite` in `backup.nix` stays `false` on a system without the secret,
because a key missing from `secrets.yaml` makes sops-nix fail every secret,
password hashes included.

The repository is a Backblaze B2 bucket, reached through B2's S3 endpoint.
The native B2 backend (`opendal:b2`) sends uploads to many `pod-…` hosts, and
`rustic init` failed on DNS lookups for them; S3 uses one host.

1. In B2, make a private bucket, set its lifecycle to "Keep only the last
   version" (otherwise files that rustic prunes stay as hidden versions and
   are still billed), and make an application key limited to that bucket.
2. `sops secrets/secrets.yaml` and add `rustic/env`, an environment file:

   ```yaml
   rustic:
     env: |
       RUSTIC_REPOSITORY=opendal:s3
       RUSTIC_PASSWORD=<long random password, letters and digits only>
       RUSTIC_REPO_OPT_BUCKET=<bucket name>
       RUSTIC_REPO_OPT_ENDPOINT=https://s3.<region>.backblazeb2.com
       RUSTIC_REPO_OPT_REGION=<region>
       AWS_ACCESS_KEY_ID=<B2 key id>
       AWS_SECRET_ACCESS_KEY=<B2 application key>
   ```

   The endpoint is on the bucket's page in B2. Credentials go in `AWS_*`, which
   the S3 backend reads directly; rustic's `RUSTIC_REPO_OPT_*` turns `_` into
   `-`, so it only works for options without an underscore.

   Keep `RUSTIC_PASSWORD` in the password manager as well. Without it the
   repository can't be read, and the copy in sops needs the machine key,
   which is itself only in `/persist`. Letters and digits only, because
   systemd and the shell in step 4 would read quotes or `$` differently.
3. Set `offsite = true`, then `nixos-rebuild switch`.
4. Create the repository once: `sudo sh -c 'set -a; . /run/secrets/rustic/env; rustic init'`.
5. Run a backup now: `sudo systemctl start rustic-backup`, and follow it with
   `journalctl -fu rustic-backup`.

## Restoring

From a btrbk snapshot (a file or two):

```sh
sudo ls /mnt/pool/snapshots                      # home.<timestamp>, persist.<timestamp>
sudo cp -a /mnt/pool/snapshots/home.<ts>/micgao/<path> ~/<path>
```

From rustic (a dead disk). Load the environment as in step 4, then:

```sh
rustic snapshots
rustic restore latest:/home /home                # paths are /home and /persist, not the snapshot path
```

After reinstalling ([install.md](install.md)), restore `/persist` before the
first boot so the sops machine key and userborn's files are back.

A restore hasn't been tested yet ([todo.md](todo.md)).
