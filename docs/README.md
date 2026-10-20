# nixcfg docs

The NixOS flake for one desktop, `XDDD`. These docs are written for its
owner and for AI agents working in the repo. The GitHub copy is mainly a
backup for reinstalling.

## Philosophy

Stateful `/home`, stateless system. `/` is recreated empty on every boot,
and system state survives only when it is listed on purpose (see
[storage.md](storage.md)). Exceptions are made where losing the state costs
real functionality, not by default: saved Wi-Fi networks, for example, are
not kept.

Following from that, there is no home-manager. Nothing in this repo writes
to `/home`; user services are NixOS `systemd.user.services` in
`/etc/systemd/user`.

## Working in this repo (agents)

- Any `nix` or `nixos-rebuild` command is fine to run. `switch` and `boot`
  need the wheel password, so when you can't run them, give the exact
  command for the owner to run.
- Never run `disko`, or any other command that changes disks (partitioning,
  `mkfs`, `btrfs subvolume` create/delete), without asking first.
- Check a change before calling it done:
  `nix build .#nixosConfigurations.XDDD.config.system.build.toplevel`, or at
  least `nix flake check`. There are no tests or formatter.
- Changes that run in the initrd (`persist` entries, `wipe-root`, kernel,
  NVIDIA) need `nixos-rebuild boot` and a reboot to take effect.
- New system state that has to survive a reboot needs a `persist` entry;
  otherwise assume it is wiped, and say so if that matters.
- Explanations belong in these docs, not in long code comments. Code keeps
  at most a one-line pointer like `# see docs/storage.md#…`. When a change
  makes a doc wrong, fix the doc in the same commit.
- Ideas and unfinished work go in [todo.md](todo.md).

## Pages

- [structure.md](structure.md): flake inputs and outputs, module map, how to add things
- [features.md](features.md): what the system does, by area
- [storage.md](storage.md): disks, partitioning, the ephemeral root, persistence
- [secrets.md](secrets.md): sops-nix, keys, adding a secret
- [install.md](install.md): rebuilding, installing, moving disks, adapting to new hardware
- [todo.md](todo.md): TODOs and ideas
