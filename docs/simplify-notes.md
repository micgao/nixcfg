# Simplifying puck.nix / letta.nix: proposal

Written 2026-11-22 by Puck (worker session), at Michael's request: *"I'm pretty sure
there's gotta be a cleaner way to achieve whatever monstrosity is in there."*
Nothing here is applied. The draft module is `nixos/ai/puck.nix.simplified`. It is
not imported, and `puck.nix` is untouched.

## Short answer

**No, the podman module isn't needed any more.** The container stopped running Puck on
2026-11-07. All that's left is an interactive shell (`puck-shell`) with a few tools,
`~/.letta` read-only and the mailbox clone read-write. Nothing in that image uses the
GPU. A bubblewrap one-liner gives the same result, and it was tested on this host
(below). Removing podman also removes `hardware.nvidia-container-toolkit`, a 1.7 GB
image store and an image rebuild on every flake update.

## (1) What the container contains and runs

- **Image** (`puck-tools`, `dockerTools.buildLayeredImage`): coreutils, bash, git,
  openssh, nodejs, ripgrep, curl, cacert. It has no `Cmd` and no letta binary.
- **Runs:** only `bash`, when someone types `puck-shell`. It is not a unit, nothing
  starts it, and it is `--rm`.
- **It isn't the letta app-server.** That's `letta-server.service` (a system unit,
  `User=puck`) in `letta.nix`. The resident `puck-listener.service` and the puck-door
  timers are plain host system units too. None of them touch podman.
- **Is it used?** The evidence says no, not since the day the server Cmd was removed:
  `~/.local/share/containers/storage/db.sql` was last written **2026-11-07 20:27**, and
  every `podman run --rm` writes it. puck's `.bash_history` (28 lines) never mentions
  puck-shell or podman. I could not check Michael's own history: `/home/micgao` is 0700,
  permission denied, not escalated.

**Is the CDI reason still true?** The fact is still true: CDI specs
(`/var/run/cdi/nvidia-container-toolkit.json`, present) are read by OCI runtimes, and
nspawn doesn't read them. The reason no longer applies, though:

- The image has nothing that uses CUDA: no driver libs, no nvidia-smi, no python or
  whisper. `--device nvidia.com/gpu=all` adds device nodes that nothing opens.
- GPU work on this host already runs as plain services with no CDI: `ollama.nix` is a
  plain `systemd.user.services` running `ollama-cuda`. On the host, NixOS's
  `/dev/nvidia*` plus `/run/opengl-driver` is all a service needs.
- `hardware.nvidia-container-toolkit.enable` is set in `puck.nix` and nowhere else
  (`nix eval` confirms it's on, and grep finds no other user).

So for any **host** service, a plain nix service is enough for the GPU. CDI only matters
if a real OCI container with a CUDA workload comes back. In that case, re-add podman and
the toolkit together, in the module that needs them.

**Seccomp / uid mapping:** the container gave no isolation that bwrap doesn't also give.
`--userns=keep-id` means it ran as uid 1001 inside and out, exactly what bwrap does by
default. It used `--network=host`, so there was no network boundary. Podman's default
seccomp profile was the only extra, and nothing in this design relied on it. It's worth
saying plainly, as `docs/puck-container.md` already does: this sandbox is *a shell with
less in view*, not a security boundary.

## (2) The three wrappers

| wrapper | does | referenced by units? | verdict |
|---|---|---|---|
| `puck-shell` | re-execs as puck, sets runtime dir, `podman run -it` the tool image with bash | no (only docs and puck-door comments that explain why the token is not under `~/.letta`) | **keep the command, swap podman for bwrap** |
| `puck-letta` | re-execs as puck, sets `XDG_RUNTIME_DIR`/DBus, `exec letta "$@"` | no; Michael's interactive way to talk to Puck | **keep** |
| `slork-letta` | re-execs as puck, `ssh -t -t micgao@pi "sudo -u slork … letta --agent <slork>"` | no; Michael's interactive way to talk to Slork | **keep** (nothing replaces it) |

No unit uses any of them. Each one is short, but most of the wrapper code is the same
elevation preamble, copied three times. That repetition is most of the "monstrosity".
The draft writes it once (`asPuck name body`). It also fixes a small inconsistency:
`slork-letta` re-execs through `"$0"`, which the puck-shell comment says must never be
done. The draft uses the store path everywhere.

Nothing has to go. Under the draft, puck-shell's first argument (`docker-archive:` image
override) goes away, and extra arguments now pass to bash (`puck-shell -c 'cmd'` works).

## (3) The draft (`nixos/ai/puck.nix.simplified`), about 110 lines instead of 310

Removed: `virtualisation.podman`, `hardware.nvidia-container-toolkit`, the image, the
`runArgs`/`volumeArgs` plumbing, and the long incident narratives in comments. The
incidents are still in git history and `docs/puck-container.md`. Per CLAUDE.md the *why*
belongs in docs, and most of those comments are history rather than why.

What carries over, and how:

| property of the podman shell | bwrap equivalent |
|---|---|
| same uid inside (keep-id) | default: user ns maps puck→puck |
| `~/.letta` read-only | `--ro-bind` |
| mailbox clone read-write | `--bind` |
| rest of home absent (token, `.ssh`, `.password-store`) | `--tmpfs /home` + only the two binds |
| fixed tool set on PATH | `buildEnv` → `--clearenv --setenv PATH` |
| host network | `--share-net` |
| disposable | nothing persists except the binds |
| GPU | **dropped** (unused) |

What changes on purpose: the sandbox sees the whole `/nix/store` (world-readable on the
host anyway, no secrets there) and `/etc` read-only (instead of the image's minimal one).
`/etc/passwd`, `/etc/group` and `resolv.conf` are symlinks into `/persist/userborn` and
`/run` here, so those three targets are bound individually. `/etc/shadow`'s target is
not bound.

**Verified 2026-11-22, without touching the running system.** The tree was copied to the
scratchpad, `puck.nix` was swapped for the draft there, and I checked that:
- the full system evaluates (`toplevel.drvPath`),
- the three wrappers build, and nixfmt passes,
- the built `puck-shell -c '…'` run as puck gives: `uid=1001(puck)`, home shows only
  `.letta` and `goodfellow-vault`, the token path does not exist, `touch ~/.letta/x`
  fails with "Read-only file system", `git` works, `curl https://cache.nixos.org` gives
  200, and `XDG_RUNTIME_DIR` is unset.

**Not verified:** an interactive TTY session (this worker has no TTY), and the
re-elevation from micgao (I am puck, so the sudo branch did not run). Run `puck-shell`
from Michael's terminal once before deleting the old module.

### To adopt it (Michael)

1. `mv nixos/ai/puck.nix.simplified nixos/ai/puck.nix`
2. Update `docs/features.md#puck` and `docs/puck-container.md`: runtime is bubblewrap,
   GPU dropped, and the "Why podman rather than nspawn" paragraph becomes history.
3. In `letta.nix:102-105`, rewrite the linger comment. Linger is **still needed**, but
   for `/run/user/<puck>` at boot (puck-listener needs a runtime dir), not for podman.
4. Optional: drop puck's pinned `subUidRanges`/`subGidRanges` in `users.nix`, which only
   rootless podman used. Leave micgao's alone unless Michael doesn't use podman himself
   (I couldn't check).
5. `nix build .#nixosConfigurations.XDDD.config.system.build.toplevel`, then
   `sudo nixos-rebuild switch --flake .`. No initrd change, so a switch is enough. After
   that, `rm -rf /home/puck/.local/share/containers` frees 1.7 GB (run as puck; podman's
   subuid-owned files may need `podman unshare rm -rf …` before the binary goes).

## Found along the way: a real bug in letta.nix (not fixed here)

`letta.nix:147-148` hardcodes `puck-listener`'s
`XDG_RUNTIME_DIR=/run/user/1000` and `DBUS_SESSION_BUS_ADDRESS=…/run/user/1000/bus`.
**1000 is micgao.** puck is **1001** (`id puck`), and `/run/user/1000` is
`drwx------ micgao`. The listener gets past the TUI's "Action Required" check because
the variable is *set*, but anything it tries to put in its runtime dir or send on the
session bus fails with EACCES. It also breaks silently if uid allocation ever shifts
(both uids are `null` in config; userborn allocates them).

Suggested fix: pin `users.users.puck.uid = 1001;` (matches live) and use
`"/run/user/${toString config.users.users.puck.uid}"` in both places. A systemd
specifier doesn't work here, because `%U` in a system unit resolves to root, not
`User=`. Needs a switch and a puck-listener restart. Check afterwards that the lease is
still claimed.

## Also noticed

- `nixos/ai/recorder.sh` is orphaned. It was the `puck-crashlog` user service, added
  in 0535e81 and dropped from puck.nix in 2ead754, and nothing imports it now. Either wire
  it back up or delete it. Its header still says `systemctl --user stop puck-crashlog`.
- `docs/features.md` still says the shell's "uid is 1000 inside" (from before stage 2).
  It's 1001.
