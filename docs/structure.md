# Flake structure

```
flake.nix                 inputs, overlay, packages, nixosConfigurations.XDDD
flake.lock
nixos/
  configuration.nix       root module: imports everything below, most settings
  hardware-configuration.nix
  disko-config.nix        Samsung RAID0 + ESP          (see storage.md)
  disko-ephemeral.nix     SK Hynix, holds /            (see storage.md)
  ephemeral-root.nix      wipe / at boot, what persists (see storage.md)
  persist.nix             the local `persist` module    (see storage.md)
  secrets.nix             sops-nix secrets              (see secrets.md)
  nix.nix                 nix daemon settings
  cachix.nix              binary caches, auto-imports cachix/*.nix
  cachix/*.nix            one file per cache
  nvidia.nix              NVIDIA driver
  gaming.nix              Steam, gamescope
  audirvana.nix           Audirvāna Studio as a user service
  mpd.nix                 mpd as a socket-activated user service
  upmpdcli.nix            upmpdcli UPnP renderer as a user service
  ollama.nix              Ollama LLM server (CUDA) as a user service
  polkitagent.nix         hyprpolkitagent as a user service
  hermes-agent.nix        Hermes Agent settings         (see features.md)
  modules/                local modules with options, imported by the file using them
    hermes-agent.nix      Hermes Agent as user services
secrets/secrets.yaml      encrypted secrets, recipients in .sops.yaml
pkgs/
  default.nix             packagesFromDirectoryRecursive over by-name/
  by-name/<name>/package.nix
```

## Inputs

| Input | Used for | Follows nixpkgs |
| --- | --- | --- |
| `nixpkgs` | nixos-unstable, from the channel tarball on channels.nixos.org | |
| `disko` | Disk layout module (`/latest` branch) | yes |
| `nix-index-database` | Prebuilt nix-index database, `comma` | yes |
| `hyprland` | Hyprland and its portal, NixOS module | no |
| `wezterm`, `ghostty` | Terminals, from upstream | no |
| `neovim` | Neovim nightly overlay | no |
| `yazi` | File manager, from upstream | no |
| `fsel` | Terminal app launcher, from upstream | no |
| `sops-nix` | Secrets (see [secrets.md](secrets.md)) | yes |
| `helium` | Helium browser and its NixOS module | yes |
| `firefox-nightly` | `firefox-nightly-bin` | no |
| `claude-desktop` | Claude Desktop for Linux | no |
| `hermes-agent` | Hermes Agent package and shared module code | no |

Inputs that don't follow nixpkgs bring their own, which is what lets their
binary caches (in `nixos/cachix/`) hit. Making one follow nixpkgs usually
means building it locally.

## Outputs

- `nixosConfigurations.XDDD`: the system. All inputs reach modules as
  `inputs` through `specialArgs`.
- `overlays.default`: adds every package in `pkgs/by-name` to `pkgs`. The
  system applies it in `nixpkgs.overlays`, so they are plain `pkgs.<name>`.
- `packages.x86_64-linux`: the same packages, buildable on their own with
  `nix build .#<name>` (unfree allowed). They are taken from a nixpkgs with
  the overlay applied, so a local package can depend on another one
  (`upmpdcli` on `libupnpp` on `libnpupnp`).

## Module map

`nixos/configuration.nix` is the only module listed in `flake.nix`. It
imports every other file in `nixos/` plus the upstream modules for disko,
sops-nix, nix-index-database, Hyprland and Helium, and holds most settings itself:
boot, networking, users, services, programs, security, portals, fonts. See
[features.md](features.md) for what those do.

There is no home-manager, on purpose. Per-user packages are in
`users.users.micgao.packages`, and user services are NixOS
`systemd.user.services`, which land in `/etc/systemd/user` without touching
<<<<<<< HEAD
`/home` (examples: `audirvana.nix`, `mpd.nix`, `upmpdcli.nix`, `polkitagent.nix`, `hermes-agent.nix`).
=======
`/home` (examples: `audirvana.nix`, `rygel.nix`, `ollama.nix`, `polkitagent.nix`).
>>>>>>> claude/project-thread-f83jlb

## Local packages

| Package | What | Update |
| --- | --- | --- |
| `audirvana-studio` | Audirvāna Studio, repackaged from its `.deb` | `pkgs/by-name/audirvana-studio/update.sh` (bash via nix-shell) |
| `unsloth-nix` | Unsloth Desktop, from its GitHub release `.deb`, in an FHS env | `pkgs/by-name/unsloth-nix/update.nu` (nushell) |
| `upmpdcli` | UPnP renderer for mpd (see [features.md](features.md#upnp-renderer)) | By hand: version and hash in `package.nix` |
| `libupnpp`, `libnpupnp` | UPnP libraries for `upmpdcli` | By hand, together with `upmpdcli` |

Each script finds the newest upstream version and rewrites the version and
hash in its `package.nix`.

## Binary caches

`nixos/cachix.nix` sets cache.nixos.org at priority 10, then imports every
`.nix` file in `nixos/cachix/`. Each of those adds one substituter and its
key: hyprland, neovim, ghostty, wezterm, yazi, nix-community and the CUDA
cache (needed because `cudaSupport = true`).

## How to add things

| To add | Do |
| --- | --- |
| A system module | Create `nixos/<name>.nix` and add it to `imports` in `configuration.nix` |
| A package from nixpkgs | `users.users.micgao.packages` for user tools, `environment.systemPackages` for system ones, or a `programs.<name>.enable` if a module exists |
| A local package | Create `pkgs/by-name/<name>/package.nix`. It is picked up automatically as `pkgs.<name>` |
| A package from a flake | Add the input to `flake.nix`, then use `inputs.<name>.packages.${pkgs.stdenv.hostPlatform.system}.<pkg>` |
| A binary cache | Drop a file in `nixos/cachix/` with `nix.settings.substituters` and `trusted-public-keys` |
| A user service | `systemd.user.services.<name>` in a NixOS module, not a unit in `/home` |
| State that must survive reboot | A `persist` entry, see [storage.md](storage.md#adding-a-persisted-path) |
| A firewall port | `networking.firewall.allowedTCPPorts` / `allowedUDPPorts` in the module that needs it |

Check with `nix flake check`, or build without switching:
`nix build .#nixosConfigurations.XDDD.config.system.build.toplevel`.
