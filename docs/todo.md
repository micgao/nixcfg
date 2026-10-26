# TODOs and ideas

Rough priority order. When an item is done, move it to "Done" with the date
and one line on what was decided.

## TODO

### Turn on off-site backups

btrbk snapshots run; rustic is written but off until it has a destination and
its `rustic/env` secret ([backups.md](backups.md#turning-on-rustic)). Then
test a restore from both layers and fix the steps in backups.md.

Maybe later: a notification when a backup fails.

### CI to replace Garnix

Goal: a push that breaks evaluation gets flagged. Cheapest is a GitHub Actions
workflow running
`nix eval .#nixosConfigurations.XDDD.config.system.build.toplevel.drvPath`.
A full build of a CUDA system may exceed hosted runners' disk and time limits.

## Ideas

- Keep the previous root as a snapshot for a few boots instead of deleting it,
  to recover lost files and diff roots for state worth persisting.

## Done

- 2026-10-26: backups are btrbk snapshots plus rustic off-site
  ([backups.md](backups.md)). Not picked: restic itself (rustic writes the same
  format, so it stays usable for restores), borg, btrbk `send` to the SK Hynix.
- 2026-10-21: userborn's files moved to `/persist/userborn`, read directly
  (`bind = false`) instead of a bind-mounted `/etc/userborn`.
- 2026-10-21: upmpdcli replaced Rygel.
- 2026-10-20: secrets with sops-nix and age keys. Not picked: agenix (one file
  per secret), hand-made hash files in `/persist` (nothing to recover from),
  systemd-creds with TPM2 (breaks if the disks move machines).
- 2026-10-18: `/` moved from tmpfs to a wiped btrfs subvolume on the SK Hynix.
