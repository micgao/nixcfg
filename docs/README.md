# nixcfg docs

The NixOS flake for one desktop, `XDDD`. Rules for working in the repo are in
[`AGENTS.md`](../AGENTS.md).

Stateful `/home`, stateless system: `/` is recreated empty on every boot, and
system state survives only when it is listed on purpose. Exceptions are made
where losing the state costs real functionality (saved Wi-Fi networks, for
example, are not kept). There is no home-manager: nothing here writes to
`/home`, and user services are NixOS `systemd.user.services`.

These docs explain what the code can't: why things are the way they are, and
the procedures around it. For *what* is enabled, read the code.

- [storage.md](storage.md): disks, the ephemeral root, persistence
- [backups.md](backups.md): btrbk snapshots and rustic off-site
- [features.md](features.md): the non-obvious parts (NVIDIA, audio, Hermes, Letta, T3 Code, Ollama, memory)
- [secrets.md](secrets.md): sops-nix keys and adding a secret
- [install.md](install.md): reinstalling, moving disks, new hardware
- [todo.md](todo.md): open work and past decisions

## Layout

```
flake.nix                 inputs, overlay, packages, nixosConfigurations.XDDD
nixos/
  configuration.nix       root module: imports everything below, most settings
  hardware-configuration.nix
  disko-config.nix        Samsung RAID0 + ESP
  disko-ephemeral.nix     SK Hynix, holds /
  ephemeral-root.nix      wipe / at boot, what persists
  persist.nix             the local `persist` module
  secrets.nix             sops-nix
  backup.nix              btrbk and rustic
  nix.nix, cachix.nix     nix settings; cachix/*.nix is one file per cache, auto-imported
  nvidia.nix, gaming.nix
  memory.nix              zram, earlyoom
  audirvana.nix, mpd.nix, upmpdcli.nix, ollama.nix, polkitagent.nix, letta.nix   user services
  hermes-agent.nix        settings; modules/hermes-agent.nix is the module
secrets/secrets.yaml      encrypted, recipients in .sops.yaml
pkgs/by-name/<name>/package.nix   local packages, auto-discovered
```

All flake inputs reach modules as `inputs` (`specialArgs`). Most inputs don't
follow nixpkgs on purpose: with their own nixpkgs their binary caches hit;
following ours usually means building them locally.

`overlays.default` adds every `pkgs/by-name` package as `pkgs.<name>`, and
`packages.x86_64-linux` exposes them for `nix build .#<name>`. Both use a
nixpkgs with the overlay applied, so local packages can depend on each other
(`upmpdcli` → `libupnpp` → `libnpupnp`). `audirvana-studio` and `unsloth-nix`
have an update script next to their `package.nix`; the UPnP packages are
bumped by hand.

## Adding things

| To add | Do |
| --- | --- |
| A module | `nixos/<name>.nix`, added to `imports` in `configuration.nix` |
| A package | `users.users.micgao.packages` (user tools), `environment.systemPackages` (system), or `programs.<name>.enable` |
| A local package | `pkgs/by-name/<name>/package.nix`; it becomes `pkgs.<name>` |
| A package from a flake | New input, then `inputs.<name>.packages.${pkgs.stdenv.hostPlatform.system}.<pkg>` |
| A binary cache | A file in `nixos/cachix/` with `substituters` and `trusted-public-keys` |
| A user service | `systemd.user.services.<name>` in a module, not a unit in `/home` |
| State that survives reboot | A `persist` entry ([storage.md](storage.md#adding-a-persisted-path)) |
| A firewall port | In the module that needs it |
