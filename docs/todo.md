# TODOs and ideas

Rough priority order. When an item is done, move it to "Done" with the date
and one line on what was decided.

## TODO

### Nix memory growth while substituting

Likely cause of the desktop freezes ([features.md](features.md#memory)). Next:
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

## Ideas

- Keep the previous root as a snapshot for a few boots instead of deleting it,
  to recover lost files and diff roots for state worth persisting.

## Done

- 2026-10-26: backups are btrbk snapshots plus rustic off-site
  ([backups.md](backups.md)). Not picked: restic itself (rustic writes the same
  format, so it stays usable for restores), borg, btrbk `send` to the SK Hynix.
- 2026-10-21: userborn's files moved to `/persist/userborn`, read directly
  (`bind = false`) instead of a bind-mounted `/etc/userborn`.
- 2026-10-21: upmpdcli replaced Rygel.
- 2026-10-20: secrets with sops-nix and age keys. Not picked: agenix (one file
  per secret), hand-made hash files in `/persist` (nothing to recover from),
  systemd-creds with TPM2 (breaks if the disks move machines).
- 2026-10-18: `/` moved from tmpfs to a wiped btrfs subvolume on the SK Hynix.
