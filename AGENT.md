# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

A single-host NixOS flake for the desktop `XDDD` (x86_64, AMD CPU, NVIDIA GPU, Hyprland). Stateful `/home`, stateless system: `/` is wiped on every boot. There is no home-manager; per-user packages live in `users.users.micgao.packages` in `nixos/configuration.nix`.

Full documentation is in [`docs/`](docs/README.md). Read [`docs/README.md`](docs/README.md) first; it has the rules for working here. Read [`docs/storage.md`](docs/storage.md) before touching anything in disko, `ephemeral-root.nix` or `persist.nix`.

## Rules

- Any `nix` or `nixos-rebuild` command is fine. Never run `disko` or other disk-changing commands (partitioning, `mkfs`, `btrfs subvolume` create/delete) without asking first.
- Explanations go in `docs/`, not long code comments. Update the relevant doc in the same commit as the change.
- Anything outside `/home`, `/nix`, `/persist` is lost on reboot unless it has a `persist` entry in `nixos/ephemeral-root.nix`.

## Commands

```sh
nix flake check                                   # evaluate all outputs
nix build .#nixosConfigurations.XDDD.config.system.build.toplevel   # build the system without switching
sudo nixos-rebuild switch --flake .               # apply on the host
sudo nixos-rebuild boot --flake .                 # apply at next boot (needed for initrd changes)
nix build .#audirvana-studio                      # build one local package (any dir under pkgs/by-name)
nix flake update [input]                          # bump flake.lock
pkgs/by-name/audirvana-studio/update.sh           # bump that package's version/hash
pkgs/by-name/unsloth-nix/update.nu                # same, in nushell
```

There are no tests or formatter configured; "does it evaluate/build" is the check.

## Layout

- `flake.nix`: one `nixosConfigurations.XDDD`, plus `overlays.default` and `packages.x86_64-linux`, both generated from `pkgs/`. All flake inputs reach modules via `specialArgs = { inherit inputs; }`; packages from inputs are referenced as `inputs.<name>.packages.${pkgs.stdenv.hostPlatform.system}.<pkg>`.
- `nixos/configuration.nix`: the root module; it imports every other file in `nixos/` and the upstream modules. New modules must be added to its `imports` list.
- `pkgs/by-name/<name>/package.nix`: local packages, auto-discovered. Adding a directory is enough; the overlay exposes it as `pkgs.<name>`.
- `nixos/cachix/`: one binary cache per file, auto-imported by `nixos/cachix.nix`.

Details, including the disk layout and persistence, are in [`docs/structure.md`](docs/structure.md) and [`docs/storage.md`](docs/storage.md).
