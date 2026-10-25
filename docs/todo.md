# TODOs and ideas

Rough priority order. When an item is done, move it to "Done" with the date
and one line on what was decided.

## TODO

### Backups for `/home` and `/persist`

There are none, and one dead Samsung loses both ([storage.md](storage.md#disk-layout)).
`/nix` can be rebuilt; the rest cannot. Plan:

1. **btrbk** (`services.btrbk`): hourly read-only snapshots of `/home` and
   `/persist`, sent incrementally to a `snapshots` subvolume on the SK Hynix.
   Create that subvolume by hand on the live system (re-running disko would
   wipe `/`), add it to `disko-ephemeral.nix`, mount it outside `/`. Check the
   size against 256 GB first (`sudo btrfs filesystem du -s /home /persist`)
   and put caches in their own subvolumes to keep them out. The SK Hynix then
   stops being disposable; update storage.md and install.md.
2. **restic** (`services.restic.backups`) from the latest snapshot to an
   external drive or a bucket, with its keys in sops.
3. Test a restore and write down the steps.

## Ideas

- Keep the previous root as a snapshot for a few boots instead of deleting it,
  to recover lost files and diff roots for state worth persisting.

## Done

- 2026-10-25: GitHub Actions evaluates on pull requests and pushes to main
  (`nix flake check --no-build`). Not a toplevel build, and not `nix eval` of
  the drv alone: flake check also requires the local packages and the overlay
  to evaluate, and `--no-build` refuses import-from-derivation instead of
  building it. Formatting stays local; nixfmt-tree moves with nixpkgs.
- 2026-10-21: userborn's files moved to `/persist/userborn`, read directly
  (`bind = false`) instead of a bind-mounted `/etc/userborn`.
- 2026-10-21: upmpdcli replaced Rygel.
- 2026-10-20: secrets with sops-nix and age keys. Not picked: agenix (one file
  per secret), hand-made hash files in `/persist` (nothing to recover from),
  systemd-creds with TPM2 (breaks if the disks move machines).
- 2026-10-18: `/` moved from tmpfs to a wiped btrfs subvolume on the SK Hynix.
