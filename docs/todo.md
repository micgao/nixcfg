# TODOs and ideas

Open work only; completed decisions belong in the relevant operational doc.

## TODO

### Convert the rest of the shell glue

[glue-law.md](glue-law.md) bans shell in Nix; `one-way-glass` is the only
unit converted so far. Still carrying shell strings (2026-11-26):
`nixos/ai/puck.nix`, `nixos/ai/letta.nix`, `nixos/pi/configuration.nix`,
`nixos/pi/forgejo.nix`, `nixos/search/letta-history-index.nix`,
`nixos/storage/backup.nix`, `nixos/storage/ephemeral-root.nix` (`wipe-root`
runs in the initrd, so it needs Python there or a different answer).

### Nix memory growth while substituting

Likely cause of the desktop freezes ([features.md](features.md#memory)).
An empty-store substitution repro reached 7.3 GB RSS after ~4,600 paths in
~10 minutes; logs are in `~/crashlog/`. Temperatures and Wi-Fi stayed normal.
Next:
confirm with the daemon (watch `nix-daemon` RSS in `~/crashlog` during a
post-GC build), then retry with a newer Nix and with lower
`max-substitution-jobs`. If it reproduces, report it to NixOS/nix with
RSS-over-time numbers. Closest existing issues:
[nix#1681](https://github.com/NixOS/nix/issues/1681) (`nix copy` memory; said
to be streaming now) and [nix#13483](https://github.com/NixOS/nix/issues/13483)
(evaluation memory grows monotonically). Clean up `~/nix-repro-store` after.

### Test a backup restore

btrbk and rustic (to Backblaze B2) both run as of 2026-10-26. Restore a file
from each layer and fix the steps in [backups.md](backups.md#restoring).

Maybe later: a notification when a backup fails.

### CI to replace Garnix

Goal: a push that breaks evaluation gets flagged. Cheapest is a GitHub Actions
workflow running
`nix eval .#nixosConfigurations.XDDD.config.system.build.toplevel.drvPath`.
A full build of a CUDA system may exceed hosted runners' disk and time limits.

### Retire `/home/puck`

Left in place as the fallback after the move to `/persist/puck`
([storage.md](storage.md#pucks-home)). Delete it once the step 6 `find` has stayed
empty for a while. Puck's hand-placed scripts in `~/bin` and `~/.local/bin`, and
the user units that run them, are still imperative; packaging or retiring them is
a separate decision.

### Close XDDD's Tailscale SSH door to micgao on the Pi

The tailnet policy lets `tag:nixos-desktop`, meaning every account on XDDD, log in to the
Pi as micgao (who has root) without a key. Puck's lanes have moved to the Pi's `puck` account.
The door stays open until Michael changes the tailnet or the Pi's Tailscale SSH setting
([id-migration-report-2026-11-26.md](id-migration-report-2026-11-26.md#what-remains-for-michael)).

## Ideas

- Keep the previous root as a snapshot for a few boots instead of deleting it,
  to recover lost files and diff roots for state worth persisting.
