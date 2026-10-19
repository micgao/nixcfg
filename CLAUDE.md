# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

A single-host NixOS flake for the desktop `XDDD` (x86_64, AMD CPU, NVIDIA GPU, Hyprland). There is no home-manager; per-user packages live in `users.users.micgao.packages` in `nixos/configuration.nix`.

## Commands

```sh
nix flake check                                   # evaluate all outputs
nix build .#nixosConfigurations.XDDD.config.system.build.toplevel   # build the system without switching
sudo nixos-rebuild switch --flake .#XDDD          # apply on the host
nix build .#audirvana-studio                      # build one local package (any dir under pkgs/by-name)
nix flake update [input]                          # bump flake.lock
pkgs/by-name/audirvana-studio/update.sh           # bump that package's version/hash
pkgs/by-name/unsloth-nix/update.nu                # same, in nushell
```

There are no tests or formatter configured; "does it evaluate/build" is the check.

## Layout

- `flake.nix` — one `nixosConfigurations.XDDD`, plus `overlays.default` and `packages.x86_64-linux`, both generated from `pkgs/`. All flake inputs are passed to modules via `specialArgs = { inherit inputs; }`; packages from inputs are referenced as `inputs.<name>.packages.${pkgs.stdenv.hostPlatform.system}.<pkg>`.
- `nixos/configuration.nix` — the root module; it imports every other file in `nixos/` and the upstream modules (disko, nix-index-database, hyprland, helium). New modules must be added to its `imports` list.
- `pkgs/by-name/<name>/package.nix` — local packages, auto-discovered by `lib.packagesFromDirectoryRecursive`. Adding a directory is enough; the overlay exposes it as `pkgs.<name>`.
- `nixos/cachix.nix` — auto-imports every `.nix` file in `nixos/cachix/`; add a binary cache by dropping a file there with its substituter and key.
- nixpkgs config sets `allowUnfree` and `cudaSupport = true` (expect CUDA rebuilds if a cache misses).

## Disks and impermanence

This is the part that needs reading several files together.

- **`disko-config.nix`**: two Samsung 970 EVO Plus NVMe drives. Disk 1 has the 512M ESP (`/boot`) and a second partition with no content of its own; disk 2's btrfs `extraArgs` pass disk 1's `-part2` to `mkfs.btrfs`, making one **RAID0 (data and metadata)** btrfs across both. Subvolumes: `/home`, `/nix`, `/persist` (all `compress=zstd,noatime,ssd`).
- **`disko-ephemeral.nix`**: the SK Hynix 256G drive, alone, with one btrfs subvolume `root` mounted at `/`. Kept in a separate file so it can be reformatted without touching the RAID0 (commands are in the file's header comment).
- **`ephemeral-root.nix`**: an initrd systemd service `wipe-root` deletes (recursively) and recreates the `root` subvolume before `sysroot.mount`, so `/` is empty on every boot. It also sets `/persist` `neededForBoot`, declares what persists, handles `/etc/machine-id` first-boot semantics, sets `+C` (nocow) on the persisted journal, and keeps `/var/log` mounted until systemd-shutdown.
- **`persist.nix`**: a small local module (`persist.directories` / `persist.files`) that bind-mounts `/persist/<path>` over `<path>` **using only initrd units** (systemd-tmpfiles + `boot.initrd.systemd.mounts`), not activation scripts. This is required because the system uses `system.nixos-init.enable` and the `/etc` overlay (`system.etc.overlay`). Ownership in entries must be numeric `uid`/`gid` (no passwd in the initrd). `bind = false` only creates the directory under `/persist` for consumers that read it there directly.

Consequences when changing the config:
- Anything outside `/home`, `/nix`, `/persist` is lost on reboot. Services that keep state under `/var/lib` etc. need a `persist.directories` entry in `ephemeral-root.nix`.
- Users are declarative (`users.mutableUsers = false`, hashed passwords inline) and managed by userborn, whose state is in `/persist/userborn`.
- Disk identity is by `/dev/disk/by-id/...`; a new machine needs those device paths changed.
- Some comments are stale from an earlier tmpfs-root setup: `persist.nix` still says "tmpfs root", and `ephemeral-root.nix` says the root subvolume is defined in `disko-config.nix` (it is in `disko-ephemeral.nix`).

## Other notable choices

`sudo-rs` and `run0` instead of sudo; `dbus-broker`; iwd without NetworkManager or dhcpcd; greetd + tuigreet; PipeWire with high sample-rate settings; `oo7` as the secret service; `scx-loader` and `tuned`. `nixos/audirvana.nix` and `nixos/rygel.nix` configure audio streaming services and open firewall ports.
