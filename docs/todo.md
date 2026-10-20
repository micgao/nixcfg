# TODOs and ideas

Rough priority order. Move an item to "Done" with the date and a line on
what was decided, so later readers know why things are the way they are.

## TODO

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
   cloud keys are secrets, so this step depends on the next TODO.
3. **Test a restore** of a file and of a whole snapshot, and write the steps
   here.

### Secrets management

Password hashes for root and micgao are committed in `configuration.nix`,
and also end up world-readable in the store (in userborn's generated
`userborn.json`). They are yescrypt hashes, slow to crack but open to an
offline attack by anyone with the repo, and backups (above) will add real
secrets. Choosing an approach is open; checked 2026-10-20 against the
sources:

- userborn supports `hashedPasswordFile` and reads it when
  `userborn.service` runs. A missing or unreadable file makes that run
  fail, so whatever provides the file must run before it.
- `system.nixos-init.enable` silently ignores `system.activationScripts`;
  only its assertions (initrd systemd, `/etc` overlay, userborn or
  sysusers) are enforced. A secrets tool must therefore run as systemd units.
- sops-nix: with userborn enabled, `sops.useSystemdActivation` defaults to
  on. User secrets (`neededForUsers`) are decrypted by
  `sops-install-secrets-for-users.service` into `/run/secrets-for-users`,
  ordered before `systemd-sysusers.service`, which userborn aliases. Other
  secrets go to `/run/secrets` after userborn, so they can be owned by
  dynamic users. Without openssh, the key is an age key file
  (`sops.age.keyFile`), kept in `/persist` (`/persist` is `neededForBoot`,
  so it is mounted in time). `sops.age.generateKey` is an activation script,
  so the key has to be created by hand.
- agenix: the same systemd path with userborn (`agenix-install-secrets`
  before sysusers, `agenix-chown` after). Identities default to the openssh
  host keys, so `age.identityPaths` has to point into `/persist`. One file
  per secret, no templating.
- Plain `hashedPasswordFile` in `/persist`, created by hand: no tooling,
  but the hashes aren't in the repo, so a reinstall or a lost `/persist`
  needs them recreated, and restic keys later would be handled the same way.
- systemd-creds (`LoadCredentialEncrypted=` with a TPM2-bound blob that can
  sit in the repo): no extra input, but the blobs only decrypt on this
  machine's TPM, so moving the disks (as was done once) or clearing the
  fTPM breaks them.

Leaning: sops-nix with two age recipients, the machine key in `/persist`
and a personal key kept outside the machine, so secrets can be edited and
recovered without the host.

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

- 2026-10-19: small cleanups: removed `boot.tmp.cleanOnBoot` (`/tmp` is on
  the wiped root) and the unused `networkmanager` and `vboxusers` groups.
- 2026-10-18: `/` moved from tmpfs to a wiped btrfs subvolume on the SK
  Hynix.
