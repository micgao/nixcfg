# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

A single-host NixOS flake for the desktop `XDDD` (x86_64, AMD CPU, NVIDIA GPU, Hyprland). Stateful `/home`, stateless system: `/` is wiped on every boot. There is no home-manager; per-user packages live in `users.users.micgao.packages` in `nixos/configuration.nix`.

Documentation is in [`docs/`](docs/README.md). Read [`docs/storage.md`](docs/storage.md) before touching anything in disko, `ephemeral-root.nix` or `persist.nix`.

## Rules

- Never run `disko` or other disk-changing commands (partitioning, `mkfs`, `btrfs subvolume` create/delete) without asking first.
- Explanations go in `docs/`, not long code comments. Update the relevant doc in the same commit as the change.
- Any `nix` or `nixos-rebuild` command is fine. `switch` and `boot` need the wheel password; when you can't run them, give the exact command.
- Check a change builds before calling it done (see Commands). GitHub Actions only evaluates, so a derivation that fails to build is still caught locally.
- Changes that run in the initrd (`persist` entries, `wipe-root`, kernel, NVIDIA) need `nixos-rebuild boot` and a reboot.
- Anything outside `/home`, `/nix`, `/persist` is lost on reboot unless it has a `persist` entry in `nixos/ephemeral-root.nix`. Say so if new state matters.
- Docs explain why, not what: don't restate option values the code already shows, they drift.
- Ideas and unfinished work go in [`docs/todo.md`](docs/todo.md).

## Commands

```sh
nix flake check                                   # evaluate all outputs
nix fmt                                           # format with nixfmt-tree
nix build .#nixosConfigurations.XDDD.config.system.build.toplevel   # build the system without switching
sudo nixos-rebuild switch --flake .               # apply on the host
sudo nixos-rebuild boot --flake .                 # apply at next boot (needed for initrd changes)
nix build .#audirvana-studio                      # build one local package (any dir under pkgs/by-name)
nix flake update [input]                          # bump flake.lock
pkgs/by-name/audirvana-studio/update.sh           # bump that package's version/hash
pkgs/by-name/unsloth-nix/update.nu                # same, in nushell
nixos/hermes-agent-version.sh                     # restamp Hermes' version after `nix flake update hermes-agent`
```

There are no tests. Locally, evaluation and a toplevel build are the check. GitHub Actions evaluates pull requests and pushes to main, and does not build: a CUDA/NVIDIA toplevel does not fit a hosted runner. The job evaluates the toplevel derivation. `nix flake check --no-build` is not used: it makes the store read-only and refuses import-from-derivation, and Hyprland reads `VERSION` from its source while that derivation is evaluated, so the check fails before the system is considered. The runner is x86_64 because the configuration takes its system from the machine evaluating it. Formatting is not checked there; `nix fmt` tracks nixfmt-tree from nixpkgs, which moves with the lock.

## Layout

- `flake.nix`: one `nixosConfigurations.XDDD`, plus `overlays.default` and `packages.x86_64-linux`, both generated from `pkgs/`. All flake inputs reach modules via `specialArgs = { inherit inputs; }`; packages from inputs are referenced as `inputs.<name>.packages.${pkgs.stdenv.hostPlatform.system}.<pkg>`.
- `nixos/configuration.nix`: the root module; it imports every other file in `nixos/` and the upstream modules. New modules must be added to its `imports` list.
- `pkgs/by-name/<name>/package.nix`: local packages, auto-discovered. Adding a directory is enough; the overlay exposes it as `pkgs.<name>`.
- `nixos/cachix/`: one binary cache per file, auto-imported by `nixos/cachix.nix`.

More in [`docs/README.md`](docs/README.md) and [`docs/storage.md`](docs/storage.md).
