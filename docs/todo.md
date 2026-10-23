# TODOs and ideas

Rough priority order. When an item is done, move it to "Done" with the date
and one line on what was decided.

## TODO

### Drop the nvidia-smi workaround

When nixpkgs#576397 lands, evaluation warns. Then delete `nvidia-smi`,
`upstreamFixed` and their two uses from `nixos/nvidia.nix`, and the section in
[features.md](features.md#nvidia-smi-workaround).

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

### CI to replace Garnix

Goal: a push that breaks evaluation gets flagged. Cheapest is a GitHub Actions
workflow running
`nix eval .#nixosConfigurations.XDDD.config.system.build.toplevel.drvPath`.
A full build of a CUDA system may exceed hosted runners' disk and time limits.

## Ideas

- Keep the previous root as a snapshot for a few boots instead of deleting it,
  to recover lost files and diff roots for state worth persisting.

## Done

- 2026-10-21: userborn's files moved to `/persist/userborn`, read directly
  (`bind = false`) instead of a bind-mounted `/etc/userborn`.
- 2026-10-21: upmpdcli replaced Rygel.
- 2026-10-20: secrets with sops-nix and age keys. Not picked: agenix (one file
  per secret), hand-made hash files in `/persist` (nothing to recover from),
  systemd-creds with TPM2 (breaks if the disks move machines).
- 2026-10-18: `/` moved from tmpfs to a wiped btrfs subvolume on the SK Hynix.
