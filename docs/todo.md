# TODOs and ideas

Open work only; completed decisions belong in the relevant operational doc.

## TODO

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

### T3 Code service, the rest

The `t3` wrapper ([features.md](features.md#t3-code)) was checked by running
the unit's `ExecStart` by hand with an empty `PATH`, not yet under the real
user manager. Still open: `t3code-desktop` (still the plain `llm-agents`
package) may install or update the service through its own copy of the code,
bypassing the wrapper; and upstream's in-service updater would download the
generic binary. Ask upstream for a way to point the runtime at an existing
install, then drop the wrapper.

### Retire `/home/puck`

Left in place as the fallback after the move to `/persist/var/lib/puck`
([storage.md](storage.md#pucks-home)). Delete it once the step 6 `find` has stayed
empty for a while. Puck's hand-placed scripts in `~/bin` and `~/.local/bin`, and
the user units that run them, are still imperative; packaging or retiring them is
a separate decision.

## Ideas

- Keep the previous root as a snapshot for a few boots instead of deleting it,
  to recover lost files and diff roots for state worth persisting.
