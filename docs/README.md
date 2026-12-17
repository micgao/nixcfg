# XDDD NixOS config

XDDD, the desktop: no Home Manager. `/home` holds user state; `/` is wiped at boot.
Read [storage.md](storage.md) before changing disks or persistence.

The flake defines one more host, not imported by XDDD: `vps-beauharnois`,
an OVH VPS paid until 2026-12-23 and then cancelled
([its README](../nixos/vps-beauharnois/README.md)).
The Pi runs PiOS, not NixOS; its old config was deleted 2026-11-29.

## Where things go

`nixos/configuration.nix` is the explicit import list, not a place for settings.

| Directory | Responsibility |
| --- | --- |
| `nixos/system/` | Boot, networking/security (`base.nix`), users and their packages, CLI programs, Nix, caches, secrets, Tailscale |
| `nixos/hardware/` | Detected hardware, GPU, memory and performance tuning |
| `nixos/storage/` | Disk layout, root wiping, persistence entries, backups and trim |
| `nixos/desktop/` | Session, fonts, portals, graphical programs, gaming and VMs |
| `nixos/audio/` | PipeWire and music services |
| `nixos/ai/` | Household agents: the Letta server, Puck's timers, Slork's door, the stoop profiles, the backend's offsite sync; Ollama and Open WebUI |
| `nixos/search/` | Letta history index |
| `nixos/modules/` | Reusable option definitions, not host settings |
| `pkgs/by-name/<name>/` | Local packages, automatically exposed by the overlay and flake |

Add host settings to the matching module, or add a focused file and import it
in `configuration.nix`. Binary caches in `nixos/system/cachix/` are auto-imported.
`system/packages.nix` configures nixpkgs; installed user packages live in
`system/users.nix`.

## Working on it

```sh
nix flake check
nix fmt
nix build .#nixosConfigurations.XDDD.config.system.build.toplevel
sudo nixos-rebuild switch --flake .
```

Use `boot` instead of `switch`, then reboot, for initrd changes (including
persistence, kernel and NVIDIA). New files must be Git-tracked for the Git flake
to see them. Package updates use their `pkgs/by-name/<name>/update.*` scripts.
Repository rules are in [AGENTS.md](../AGENTS.md).

### Languid CLI

`languid` is installed from `pkgs/by-name/languid` (in
`users.users.micgao.packages`); `nix run .#languid -- --version` runs it from
the checkout. The package provides its own Node and pi, without an npm
install or a Node shell. It uses the normal Languid sign-in state; building it does not sign in or
change any runner services. Update the release and pnpm dependency pins
in `pkgs/by-name/languid/package.nix`, not with `languid update`.

### Freehand CLI

`freehand` is `pkgs/by-name/freehand`, installed in `users.users.micgao.packages`.
It is built from the GitHub tag, not PyPI (`freehand-ai` lags), and it needs
the Anthropic Python SDK 1.x, while nixpkgs has 2.x: 2.x sends the API key as
`Authorization: Bearer` instead of `x-api-key`, and Anthropic-compatible
endpoints reject that. The package overrides nixpkgs' `anthropic` to the
version upstream's `uv.lock` pins, and `update.nu` bumps both together.

### Letta history search

Run `qmd-history-refresh` manually to export transcripts and update the history
index. It uses the packaged Python, Letta and QMD. It verifies the seat's QMD
database before exporting or indexing because QMD can otherwise select a
parent project or the user's global index. `QMD_INDEX_ROOT` selects the
project root containing `.qmd/index.yml` or `.qmd/index.yaml`.

## Operational notes

- [Storage](storage.md): persistence and boot-order traps
- [Backups](backups.md): off-site setup and restore
- [Secrets](secrets.md): keys and recovery
- [Install](install.md): reinstalling or moving hardware
- [Glue law](glue-law.md): no shell in Nix; glue is Python under `pkgs/by-name`
- [TODO](todo.md): unfinished work
