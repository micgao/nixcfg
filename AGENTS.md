# Working in nixcfg

## What this is

The flake configures the `XDDD` desktop (x86_64, AMD CPU, NVIDIA GPU, Hyprland) and the [Beauharnois VPS](nixos/vps-beauharnois/README.md). On XDDD, `/home` persists and `/` is wiped on every boot. Michael's packages are declared in `users.users.micgao.packages` in `nixos/system/users.nix`.

Documentation is in [`docs/`](docs/README.md). Read [`docs/storage.md`](docs/storage.md) before touching anything in disko, `ephemeral-root.nix` or `persist.nix`.

## Rules

- Never run `disko` or other disk-changing commands (partitioning, `mkfs`, `btrfs subvolume` create/delete) without asking first.
- Explanations go in `docs/`, not long code comments. Update the relevant doc in the same commit as the change.
- Any `nix` or `nixos-rebuild` command is fine. `switch` and `boot` need the wheel password; when you can't run them, give the exact command.
- Check a change builds before calling it done (see Commands).
- Changes that run in the initrd (`persist` entries, `wipe-root`, kernel, NVIDIA) need `nixos-rebuild boot` and a reboot.
- On XDDD, state written to the root subvolume is lost on reboot. Use an existing persistent mount or a `persist` entry when new state must survive.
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
pkgs/by-name/magpie/update.nu                     # same, also refreshes rev and vendorHash
```

Check system changes by building XDDD. Packages with `passthru.tests` also have runnable tests, for example `nix run .#slork-door.tests`.

## Layout

- `flake.nix`: `nixosConfigurations.XDDD` and `nixosConfigurations.vps-beauharnois` (see its README), plus `overlays.default` and `packages.x86_64-linux`, both generated from `pkgs/`. All flake inputs reach modules via `specialArgs = { inherit inputs; }`; packages from inputs are referenced as `inputs.<name>.packages.${pkgs.stdenv.hostPlatform.system}.<pkg>`.
- `nixos/configuration.nix`: import-only host index. Settings are grouped under `system/`, `hardware/`, `storage/`, `desktop/`, `audio/`, `ai/` and `search/`; reusable option definitions live in `modules/`. Add new host modules to the index.
- `pkgs/by-name/<name>/package.nix`: local packages, auto-discovered. Adding a directory is enough; the overlay exposes it as `pkgs.<name>`.
- `nixos/system/cachix/`: one binary cache per file, auto-imported by `nixos/system/cachix.nix`.

More in [`docs/README.md`](docs/README.md) and [`docs/storage.md`](docs/storage.md).
