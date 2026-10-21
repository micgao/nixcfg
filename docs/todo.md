# TODOs and ideas

Rough priority order. Move an item to "Done" with the date and a line on
what was decided, so later readers know why things are the way they are.

## TODO

### Drop the nvidia-smi workaround

When `nix flake update nixpkgs` brings in nixpkgs#576397, evaluation warns;
then delete `nvidia-smi`, `upstreamFixed` and the two lines using them from
`nixos/nvidia.nix`, and the section in
[features.md](features.md#nvidia-smi-workaround).

### Backups for `/home` and `/persist`

Today there are none, and the RAID0 means one dead Samsung loses `/home`,
`/nix` and `/persist` (see [storage.md](storage.md#risk)). `/nix` can be
rebuilt from this repo; `/home` and `/persist` cannot.

A backup plan usually has three layers, each covering a different failure:

| Layer | Protects against | Tool |
| --- | --- | --- |
| 1. Local snapshots of `/home` | Deleting or overwriting a file by mistake | btrfs snapshots, managed by btrbk or snapper |
| 2. Copies on another disk in the machine | One Samsung dying | `btrfs send` of those snapshots to the SK Hynix |
| 3. Copies outside the machine | Losing the whole machine, or all disks at once | restic or borg to an external drive or a cloud bucket |

Suggested path, one step at a time:

1. **Layers 1 and 2 with btrbk.** NixOS has a module (`services.btrbk`).
   One btrbk instance can take hourly read-only snapshots of `/home` and
   `/persist`, keep a short history on the RAID0, and send them
   incrementally to a `snapshots` subvolume on the SK Hynix with a longer
   history. Needed changes:
   - Add a `snapshots` subvolume to `nixos/disko-ephemeral.nix`. On the live
     system it has to be created by hand (`btrfs subvolume create`) because
     re-running disko there would wipe `/`.
   - Mount it somewhere outside `/`, e.g. `/snapshots`, with
     `neededForBoot` off.
   - Leave `wipe-root` as it is: it only deletes the `root` subvolume.
   - Check the size first: `sudo btrfs filesystem du -s /home /persist`
     against the SK Hynix's 256 GB, minus what `/` uses. Excluding caches
     (`~/.cache`, game libraries) by putting them in their own subvolumes
     keeps them out of snapshots.
   - Update [storage.md](storage.md): the SK Hynix stops being disposable,
     and [reformatting it](install.md#reformatting-the-ephemeral-disk)
     destroys the backups.
2. **Layer 3 with restic.** NixOS has `services.restic.backups`. Point it at
   the latest btrbk snapshot (a consistent, read-only view) and an external
   drive or a cloud bucket such as Backblaze B2. Its repository password and
   cloud keys are secrets, so sops-nix (see [secrets.md](secrets.md)) holds them.
3. **Test a restore** of a file and of a whole snapshot, and write the steps
   here.

### CI to replace Garnix

Garnix used to build the system on every push for free; it is gone after
joining Shopify. The goal is "a push that breaks evaluation or the build
gets flagged".

- Cheapest: a GitHub Actions workflow that installs Nix and evaluates the
  system (`nix eval .#nixosConfigurations.XDDD.config.system.build.toplevel.drvPath`).
  Fast and free, catches most mistakes, builds nothing.
- Full build on GitHub-hosted runners: free for public repos, but a CUDA
  system and NVIDIA modules may hit the runners' disk and time limits even
  with the binary caches.
- Self-hosted: a GitHub runner on this desktop, or a hosted Nix builder.
  Look for a free Garnix replacement first.

## Ideas

- Keep the previous root as a snapshot for a few boots instead of deleting
  it in `wipe-root`, so a file lost at reboot can be recovered, and the two
  roots can be diffed to find state worth persisting.

## Done

- 2026-10-20: secrets with sops-nix and age keys (see
  [secrets.md](secrets.md)); user passwords now come from it. Not picked:
  agenix (one file per secret, no templates), hand-made hash files in
  `/persist` (nothing in the repo to recover from), systemd-creds with TPM2
  (breaks if the disks move machines or the fTPM is cleared).
- 2026-10-20: persisted paths mirror the system path under `/persist`;
  userborn's files moved from `/persist/userborn` to `/etc/userborn`
  (see [storage.md](storage.md#userborn)).
- 2026-10-19: small cleanups: removed `boot.tmp.cleanOnBoot` (`/tmp` is on
  the wiped root) and the unused `networkmanager` and `vboxusers` groups.
- 2026-10-18: `/` moved from tmpfs to a wiped btrfs subvolume on the SK
  Hynix.
