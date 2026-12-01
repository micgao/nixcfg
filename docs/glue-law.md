# Glue law

Ruled by Michael, 2026-11-26: **no shell in nixcfg.** Glue that has to run
(boot fixups, timers, wrappers) is a real script file in one language,
Python. Nix declares it; it does not contain it.

## Why

Shell inside a Nix string is two languages escaped into each other
(`''${x[@]}`, `'\''`), cannot be linted or tested on its own, and fails
quietly: a `find | xargs ... || true` pipeline swallows the error that
mattered. A script file can be read, run against a fake tree, and checked
before it reaches a boot.

## The convention

- **Language:** Python 3, standard library only unless there is a reason.
  Run external tools with `subprocess.run([...])` and an argument list, never
  a command string or `shell=True`.
- **Place:** `pkgs/by-name/<name>/`, beside a `package.nix`. The overlay picks
  it up as `pkgs.<name>`, so modules say `lib.getExe pkgs.<name>`.
- **Packaging:** `writers.writePython3Bin`, given the file (not a string).
  Tools the script calls go on `PATH` through `makeWrapperArgs`, a list. The
  writer runs flake8 at build time, so style errors fail the build.
- **What Nix says:** where the script runs and as whom: the unit, `User=`,
  ordering, the arguments it is given. Never what it does.
- **Tests ride with the script:** `test_<name>.py` in the same directory,
  stdlib `unittest`, exposed as `passthru.tests`. Tests that need real users
  or ACLs cannot run in the build sandbox, so they are an app:
  `nix run .#<name>.tests` (from a checkout you do not own, `path:.#`).
  The script takes its target as an argument so tests can point it at a
  temp tree.
- **Never:** `writeShellApplication`, `writeShellScript`, `script = ''…''`,
  `ExecStart = "sh -c …"`, or shell in `postInstall`-style hooks we write.
  Upstream derivations' own builders are not ours and are out of scope.

## Converting a unit

Port the behaviour first, then the tests, then run the tests against
both the old and new version; they should pass on both, and fail on a
mutant with the key step removed. `one-way-glass` was the first one
converted, and is the example to copy; it was retired 2026-12-01 with the two-user
split that justified it — its source lives in this repo's git history.
