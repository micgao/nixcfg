# TODOs and ideas

Open work only; completed decisions belong in the relevant operational doc.

## TODO

### Convert the rest of the shell glue

Runtime scripts to convert under the [glue law](glue-law.md):

- `storage/ephemeral-root.nix`: `wipe-root` runs in the initrd, so it needs
  Python there or a different answer;
- `hardware/gpu-wedge-capture.nix`: a `writeShellScript`;
- `ai/slork-door.nix`: `slork-heartbeat`'s `script` (an awk pipe into
  `slork-talk`);
- `ai/household-backend-sync.nix`: its `script` (one `rsync` call, which
  could be a plain `ExecStart`);
- `search/`: `refresh.sh` and the `qmd-history-refresh` wrapper.

### Nix memory growth while substituting

A candidate cause of the desktop freezes, beside the GPU wedges that
`hardware/gpu-wedge-capture.nix` records.
An empty-store substitution repro reached 7.3 GB RSS after ~4,600 paths in
~10 minutes. Temperatures and Wi-Fi stayed normal. The repro's logs
(`~/crashlog/`) and store (`~/nix-repro-store`) are gone.
Next:
confirm with the daemon (watch `nix-daemon` RSS during a post-GC build),
then retry with a newer Nix and with lower `max-substitution-jobs`. If it
reproduces, report it to NixOS/nix with RSS-over-time numbers. Closest
existing issues:
[nix#1681](https://github.com/NixOS/nix/issues/1681) (`nix copy` memory; said
to be streaming now) and [nix#13483](https://github.com/NixOS/nix/issues/13483)
(evaluation memory grows monotonically).

### Test a backup restore

btrbk and rustic (to Backblaze B2) both run as of 2026-10-26. Restore a file
from each layer and fix the steps in [backups.md](backups.md#restoring).

Maybe later: a notification when a backup fails.

### Confirm CI flags a broken push

The Gradient worker workflow accepts an evaluation ID on dispatch. Verify
that a failing evaluation on a test branch produces a visible failure check
on the corresponding commit.

## Ideas

- Keep the previous root as a snapshot for a few boots instead of deleting it,
  to recover lost files and diff roots for state worth persisting.
