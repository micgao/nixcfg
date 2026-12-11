# Backups

`nixos/storage/backup.nix`. What needs backing up is `/home` and `/persist`. `/` is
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
rustic writes restic-compatible repositories, so restic is a fallback for
restores. Local snapshots cannot protect against RAID0 disk failure.

## Schedule

XDDD persists timer stamps, so btrbk can catch up after downtime. The rustic
timer runs every four hours and once about an hour after the system manager
starts. That startup run gives a recently booted machine a chance to send
its latest snapshots off site before the next calendar slot.

## Excluded from rustic

Caches, Steam, the Trash, libvirt images (the Whonix VMs can be rebuilt) and
Ollama models (can be downloaded again). Any directory holding `CACHEDIR.TAG`
or `.nobackup` is skipped too, which is the easy way to exclude something
else. btrbk snapshots include everything, since they are on the same disk.

## Setting up rustic (done on XDDD)

The two `stat failed NotFound … path=config` warnings on `rustic init` are
normal: it is checking that no repository exists yet.

On XDDD this is done: `offsite = true` in `backup.nix`. The steps below are
the setup as performed, kept for a rebuild or a new machine. Leave `offsite`
`false` on a system without the secret, because a key missing from
`secrets.yaml` makes sops-nix fail every secret, password hashes included.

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
3. Make sure `offsite = true` in `backup.nix`, then `nixos-rebuild switch`.
4. Create the repository once: `sudo sh -c 'set -a; . /run/secrets/rustic/env; rustic init'`.
5. Run a backup now: `sudo systemctl start rustic-backup`, and follow it with
   `journalctl -fu rustic-backup`.

## Restoring

From a btrbk snapshot (a file or two):

```sh
sudo ls /mnt/pool/snapshots                      # home.<timestamp>, persist.<timestamp>
sudo cp -a /mnt/pool/snapshots/home.<ts>/micgao/<path> ~/<path>
```

For a disk replacement, select the latest snapshot for each source separately.
The backup job records `/home` and `/persist` in successive snapshots, so
the newest snapshot overall may contain only the other source. With the new
subvolumes mounted under `/mnt`, run in a root shell with the rustic
repository environment loaded:

```sh
rustic snapshots
rustic restore --filter-paths-exact /home latest:/home /mnt/home
rustic restore --filter-paths-exact /persist latest:/persist /mnt/persist
```

After reinstalling ([install.md](install.md)), restore `/persist` before the
first boot so the sops machine key and userborn's files are back.

Restoring a file from XDDD's actual backups is still an [open check](todo.md).
