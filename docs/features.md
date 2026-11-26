# Service notes and workarounds

Settings live in the [modules](README.md#where-things-go); this page records
operational caveats and why local adaptations exist.

## NVIDIA

`nixos/hardware/nvidia.nix` loads the driver early. CUDA builds use the cache
in `nixos/system/cachix/cuda.nix`.

## Audio

`nixos/audio/` uses user services so music state survives in `/home` without
persistence entries. PipeWire's allowed rates let the DAC follow the source.
Start music services with `systemctl --user start <name>`; MPD also starts on
its localhost socket. MPD's state path is explicit because 0.24 does not
expand `$XDG_STATE_HOME`.

Audirvāna needs `cap_sys_nice` and fixed remote/UPnP ports. upmpdcli replaces
Rygel (whose plugins crashed), forwarding UPnP AV to MPD; OpenHome is not
needed. **UPnP is unauthenticated:** peers can control playback and request
URLs. Its firewall openings are restricted to Wi-Fi. The `wl+` wildcard is
iptables-specific; revisit it if switching to nftables.

The local UPnP packages try OpenWrt's mirror first because upstream often hangs.

## REAPER on Wayland

REAPER draws through SWELL and loads `libSwell.so` from its own install
directory, so `pkgs/by-name/reaper-wayland/` is stock `reaper` with that file
replaced by the experimental `swell-wayland` build (WDL PR #40). It has to be a
real copy inside the variant's `$out`, not a symlink farm: REAPER resolves the
library next to its real executable. Copying it before fixup is safe because
autoPatchelf takes the search paths for libraries already in `$out` from their
existing RUNPATH, so the Wayland and libdecor dependencies resolve.

The plain `reaper` attribute is untouched.

`~/.config/REAPER/libSwell-user.colortheme` is a symlink to the live theme file
in the main checkout at `/srv/goodfellow/repos/nixcfg`, not to the store or to a
worktree. Edits to that file take effect the next time REAPER starts, with no
rebuild. The link comes from `homeLinks` (below), so it appears when micgao's
user manager next starts, not at switch time. To create it straight away after
the first switch, run `systemctl --user start systemd-tmpfiles-setup`. If the
checkout moves, the link dangles and REAPER falls back to its default colours.

To roll back to stock REAPER, swap `reaper-wayland` for `reaper` in micgao's
packages, drop `./audio/reaper.nix` from `configuration.nix`, switch, and
`rm ~/.config/REAPER/libSwell-user.colortheme`. tmpfiles never removes a link
it stops managing.

### Home links (`home-links.nix`)

`nixos/modules/home-links.nix` is the stand-in for Home Manager's
`mkOutOfStoreSymlink`. Each entry becomes an `L+` rule in that user's
`systemd.user.tmpfiles`, which the user manager applies on every start. `L+`
rather than `L` so that a regular file already at the path, such as a copy
left by an older setup, is replaced instead of blocking the link. Parent
directories are created as the user, so they belong to them. Targets are
plain absolute paths outside the store; nothing checks they exist at build
time, because the point is that they can change without a rebuild.

## Puck (tool sandbox)

**This is not where Puck runs.** `nixos/ai/letta.nix` is the only server: it owns
`/persist/puck/.letta`, runs as `puck`, and pushes memory. `nixos/ai/puck.nix` defines a
rootless podman container that is a *shell with tools and a read-only view of the
state*. Read [puck-container.md](puck-container.md) before changing it — that file has
the why, this one the how.

**`puck-shell` is the only entry point, and it elevates itself.** Just run `puck-shell`;
it re-execs itself as `puck` and sets `XDG_RUNTIME_DIR`/`DBUS_SESSION_BUS_ADDRESS`,
which `sudo -u puck` does not provide. The older documented form
(`sudo -u puck -H puck-shell`) failed in practice — a `chdir` error once, a missing
runtime dir the next time — so the environment setup lives in the wrapper now instead
of in instructions someone has to remember.

**What it deliberately lacks** (all removed 2026-11-07):

- **No `letta-patched` in the image.** With the binary present and the state mounted,
  typing `letta` would start a second server against the same memory — the problem that
  removing the server `Cmd` was meant to solve. Removing the documented route is not the
  same as removing the capability; both had to go.
- **No server `Cmd`, and no `puck-container` wrapper.** That wrapper existed only to
  launch the detached server.
- **`.letta` is mounted `read-only`.** A sandbox gets to look at the memory, not change
  it. Binds carry a mode per path now, so a future bind cannot inherit `rw` by accident.
- **No SSH mounts.** The deploy key and `known_hosts` were previously bind-mounted
  "deliberately", on the theory the container pushed. It does not — the host service
  pushes memory, and the mailbox crosses by push from the host. A private key in a
  sandbox that has no use for it is a given permission, not a permission failure, and
  calling it one was the mistake.

It is not a systemd unit on purpose — a rootless user container belongs to the user
manager, and a system unit would run it as root, defeating the ownership boundary. The
exact arguments live in the module, so if it breaks the command is in the file rather
than in someone's shell history.

The image is built from this flake, so a flake update reaches it on the next rebuild.
State is bind-mounted from `/persist/puck/.letta` (read-only), so the container can be
destroyed and rebuilt without touching the memory; nothing important lives in its own
writable layer (which `/` wiping would take anyway). Container storage lives under the
user's `~/.local/share/containers` and the subuid range is
pinned in `nixos/system/users.nix`, so neither needs a `persist` entry.

**No instance juggling needed any more.** That whole dance — stop the server, work in
the container, restart the server — existed because the container ran a *server* against
the memory. It does not now: the state is mounted read-only, and there is no `letta` in
the image. So the container can run at the same time as the host service, safely:

```sh
puck-shell            # bash, tools, and a read-only /persist/puck/.letta
exit                  # --rm cleans up
```

If you ever *do* want to work on live state, that is the host service's job, not the
sandbox's — start a conversation on the host instead of trying to do it from inside.

The next instance simply reads what the last one wrote; there is no copy or sync
step. Two things to know: the container's conversation history is separate (same
memory, different thread), and a heartbeat that fires while the container is up
runs there, not on the host.

Verified 2026-11-07: starts, uid is 1000 inside, `~/.letta` is visible and
readable, exiting leaves no container behind. Not yet verified: running a real
conversation from inside, and anything touching the network.

Two known gaps, both deliberate: networking is host, so the blast-radius benefit is
not banked yet; and the uid is still 1000, so through the bind mount Puck can
still write his own memory.
Both land in later stages.

## Puck's user services

`nixos/ai/puck-services.nix` declares Puck's two always-on user services — the
aven sync daemon and his Proton Mail Bridge — and supersedes the hand-maintained
unit files in `/persist/puck/.config/systemd/user` (last state preserved in git
on the branch that introduced the module). Both are gated with
`ConditionUser=puck`: the units live in the shared `/etc/systemd/user` tree and
the `wantedBy` symlinks are shared too, so the condition is what keeps them from
starting under anyone else's manager (skipped there, not failed).

**Aven daemon** runs the same `aven` package micgao's account carries, from the
`llm-agents` input, so there is one version and one store path for the tool
across the machine. The db is the long-lived file under `/persist/puck/.local/state/aven/`.
The hand unit carried a PATH captured from an interactive shell (binutils and
pkgconf wrappers, pciutils, a Hyprland helper). It is not needed: against a copy
of the db in `/tmp`, `aven list` and `aven search` run clean with
`PATH=/run/current-system/sw/bin:/usr/bin:/bin` and nothing else (tested
2026-11-26, aven 0.1.56), and the daemon never worked by shelling out to any of
those tools. The unit therefore sets no PATH.

**Proton Mail Bridge (puck's)** is a separate unit named `puck-protonmail-bridge`
because the name `protonmail-bridge` is already taken by the nixpkgs module
(`services.protonmail-bridge`, enabled in `base.nix`): that shared unit binds to
`graphical-session.target` and serves micgao's account, and its environment
cannot carry puck's overrides without changing micgao's too. Puck's runs from
`default.target` so it works headless, with three environment values inherited
from the retired `protonmail-cli` shim:

- `PATH` leads with puck's profile so Bridge finds `pass` and `gpg`; without
  them Bridge never sees the Pass helper. (`pass` and `oo7` also ride the shared
  module's `path`, so they resolve from the store regardless.)
- `DBUS_SESSION_BUS_ADDRESS` must be set, or godbus falls back to dbus-launch
  and panics parsing its output ("slice bounds out of range [90:63]"). It points
  at a socket that does not exist on purpose: Bridge probes the Secret Service
  first, and on a headless session with oo7 that probe hangs ("Creating keychain
  list" and nothing more). A failed connection makes the probe fail in ~1s and
  Bridge falls through to `pass`.
- `XDG_RUNTIME_DIR` is pinned to `/run/user/1001` (puck's uid is pinned in
  `users.nix`, so the number is stable).

**Migrating (once):** puck's home is ahead of `/etc` in the unit load path, so
the old hand-maintained files shadow the declarative ones until removed. After
the first switch, as puck:

```sh
rm ~/.config/systemd/user/aven-daemon.service \
   ~/.config/systemd/user/protonmail-bridge.service \
   ~/.config/systemd/user/default.target.wants/aven-daemon.service \
   ~/.config/systemd/user/default.target.wants/protonmail-bridge.service
systemctl --user daemon-reload
systemctl --user restart aven-daemon puck-protonmail-bridge
```

The enable symlinks were stale anyway — they pointed at `/home/puck/...` and
still worked only because systemd loads the unit by name. `~/.local/bin/protonmail-cli`
may be removed with the unit; nothing else references it.

## One-way glass

`nixos/system/one-way-glass.nix` lets micgao read Puck's home without Puck
being able to read micgao's. It runs at boot as `puck`, because only the owner
may set ACLs; that is also why files owned by someone else are left alone. Puck's
home is `/persist/puck`; the old `/home/puck` is retired and not covered.

Directories get a default ACL, so files created later are readable too. The
`secret` list is the exception: credential files, and whole directories of
them (GnuPG private keys, the password store, browser profiles), are neither
granted nor walked. ssh and msmtp also refuse a file whose mode shows a group
bit, which an ACL mask does. The list was built from what is actually on disk
(2026-11-26); when Puck gains a new credential, add it.

Skipping is not enough on its own: a file created in a shared directory
inherits the default ACL, and earlier grants stay put. So each run also
removes micgao's entries from everything on the list, and fails if one
remains. Between boots a rewritten credential in a shared directory (such as
`.codex/auth.json`) can be readable again until the next run; whole-directory
entries do not have that gap.

## Letta

`nixos/ai/letta.nix` runs `letta-server` as a **system** unit under `User=puck`, with
puck's `~/.letta` (since 2026-11-07; it used to be a user service). Sign in with
`letta` as puck first. A rebuild **does** restart it whenever the unit changes,
because NixOS restarts changed system units on `switch`. That interrupts any turn in
flight, so switch between scheduled fires. To restart it by hand, run
`sudo systemctl restart letta-server`.

Letta probes sandboxing by running `bwrap --ro-bind / / --unshare-user /bin/true`.
NixOS has no `/bin/true`, so the probe fails and the memory subagent runs
unsandboxed. **The tmpfiles link this doc used to describe was never actually
installed** — no `bin/true` rule exists in the config, and `/bin/true` is absent
on this host (checked 2026-11-07). The failure is a missing path, not missing
namespaces: with `true` from `PATH`, the same bwrap invocation exits 0. Fix it
either by installing the link or by upstream using a PATH lookup; until one of
them happens, memory subagents run unsandboxed, and that is the known state.
Bubblewrap is on the unit's PATH only; the interactive CLI needs it installed
separately.

**Scheduled turns (puck-door, added 2026-11-20).** `nixos/ai/puck-door.nix` defines
`puck-heartbeat.timer` and `puck-letters.timer`, each starting a oneshot. The heartbeat
timer only ticks: its dispatcher fires a turn when the last turn's own envelope says one
is due. Each fire runs one turn through the Agent SDK door in `/persist/puck/puck-door` (a plain
home dir like the Pi's `~/slork-door`, not managed here). `Persistent=true`
catches up a fire missed while the machine was off. Each job writes
into one persistent conversation; the conversation id and ledger are in
`~/.local/state/puck-door/`. The door reaches the App Server on the fixed
`ws://127.0.0.1:4610`, pinned in `letta.nix`. That port was ephemeral before, and
nothing read it back.

The App Server requires a capability token on every websocket connection, loopback
included (`--ws-auth capability-token`). Its `ExecStartPre` creates the token at
`/persist/puck/.config/letta-app-server/token` (0600, never in this repo), and the door
reads it via `PUCK_TOKEN_FILE`. The token is deliberately not under `~/.letta`,
because puck-shell mounts that directory and shares host loopback. Rotate the token by
deleting the file and restarting letta-server; the server reads it once, at start.

The door units are `Requisite=` letta-server, so a fire never starts a server that
was stopped on purpose. Catch-up depends on the timer stamps in
`/var/lib/systemd/timers` surviving the ephemeral root ([storage.md](storage.md)).

Heartbeat and letters no longer come from crons.json, which keeps unrelated tasks.
The permission decision and its evidence are in `/persist/puck/puck-door/README.md`.

Local fixes in `pkgs/by-name/letta-patched/`: the package is named for what it is,
not for the upstream it patches.

- **Model catalog:** pi-ai catalogs are bundled into `letta.js`; relogin/cache
  clearing cannot add missing models. `catalog-additions.json` supplies entries
  copied from newer pi-ai data. The patch fails if entries already exist or
  anchors disappear: remove additions as upstream catches up. It is `{}` at
  0.34.60 — Haiku 5.5 was the last addition, and pi-ai now ships all three of
  its catalog entries itself. An empty file is not dead: the splice still runs
  and fails loudly if the `flattenChatModelCatalog` call moves.
- **Core memory:** string-form `replaceAll` interprets dollar patterns in memory
  as replacement syntax, potentially duplicating the base prompt. The patch
  uses a callback for literal insertion and fails when upstream changes/fixes
  the line. Remove it then, and restart the service after switching.
- **Reasoning, DeepSeek (the whole story, checked 2026-11-18):** reasoning is
  drawn in the chat live and on replay; nothing hides it — the old
  `patch-hide-reasoning.mjs` is gone (see
  `git log -- pkgs/by-name/letta-patched/patch-hide-reasoning.mjs`). Ctrl+T is
  a **tier cycle** (off → low → high → max), not a visibility switch, and on
  DeepSeek it did nothing at all until `patch-deepseek-reasoning.mjs`:
  - **The effort never reached the provider.** `stream5` sends
    `reasoning_effort`/`thinking` only when the catalog model's
    `compat.supportsMidConvoEffort` is true (`getConfigurationUpdateEffort`
    returns undefined otherwise, and `getCompat2` defaults it to false); the
    bundled `deepseek-flash` and `deepseek-v4-pro` entries set neither that
    flag nor `supportsReasoningEffort`. Evidence: 25,616 DeepSeek turns in
    `~/.letta/lc-local-backend/conversations/*/messages.jsonl`, every one
    `usage.reasoning = 0`; a direct API call with `reasoning_effort: "high"`
    returns `reasoning_content` every time. The patch sets both flags.
  - **The cycle did not persist it.** Upstream's handler patches
    `model_settings` for OpenAI and Anthropic only; the patch adds a
    `deepseek`/`zai`/`moonshot` branch writing the top-level `reasoning_effort`
    that `patch-reasoning-tab.mjs` already reads.
  - **The key was gated.** `reasoningTabCycleEnabled` defaults to `false`;
    `patch-reasoning-tab.mjs` sets it true and fixes the `/reasoning-tab` usage
    text. It does not rewrite an existing `~/.letta/settings.json` — if the key
    is missing there, `/reasoning-tab on` sets it.
  - _Why it was turned off at all (2026-11-14):_ DeepSeek streamed reasoning
    indistinguishably from replies with no working off-switch. With the cycle
    live and the effort on the wire, that off-switch is `none` on Ctrl+T. If
    reasoning ever appears with the cycle unable to stop it, the hiding patch
    is in git history and is the fallback.
  - **Verify a rebuild positively, never from the store path:** the bundle must
    carry `PATCHED-BY-NIXCFG: deepseek-effort`, and a fresh conversation's
    `usage.reasoning` must be nonzero.

## Slork chat

`nixos/ai/slork-chat.nix` puts Slork's terminal client in micgao's environment, because
micgao cannot read Puck's home. The tunnel runs as micgao to use that account's SSH
access to the Pi. Before the first switch, stop and disable Puck's user unit
(`systemctl --user disable --now puck-slork-tunnel` as puck): it holds the same port.

The token is the sops secret `slork-chat/token`, committed as a placeholder until the real
one is set ([secrets.md](secrets.md)). Chat fails to authenticate until then. Client state
in `/var/lib/slork-chat` is persisted ([storage.md](storage.md#what-persists)).

The `porch` input is a local path, so the lock records the hash of the whole directory,
including uncommitted files and `target/`. After that checkout changes, run
`nix flake update porch` to pick the change up.

## Rex

An account can only be chosen in a network address, so the login server is also reached
through Tailscale Serve, which needs HTTPS certificates enabled for the tailnet. Serve
does not tell Rex who a tagged device is, so tagged devices would need a `tailnet://`
listener and a `tailscale:tag:` principal. A caller allowed exactly one account gets it
without asking.

Serve is for people on other devices. On this host, run `rex` as puck with
`sudo -u puck XDG_RUNTIME_DIR=/run/user/1001`, which reaches Puck's own server directly.

## DeepSeek Harness

The local `pkgs/by-name/dsh/` override supplies Node and pnpm on DSH's runtime
PATH. The upstream launcher invokes Node by absolute path but does not expose
pnpm, so plugin installation otherwise fails with `spawn pnpm ENOENT`. Keeping
these dependencies in the wrapper also covers launches outside an interactive
shell without adding global development tools.

After switching the system configuration, restart the Harness process so it
inherits the new wrapper PATH, then retry plugin installation. Remove this
override once upstream supplies these runtime dependencies.

## Ollama

`nixos/ai/ollama.nix` keeps models in `~/.ollama` rather than a wiped
`/var/lib/ollama`. For Hermes, use `http://127.0.0.1:11434/v1` and set
`OLLAMA_CONTEXT_LENGTH = "65536"`: Hermes requires at least 64k context.

## Memory

`nixos/hardware/memory.nix` uses earlyoom because zram can cause prolonged
thrashing before the kernel OOM killer acts. Default systemd-oomd watches no
cgroups here. earlyoom prefers killing Nix over the desktop; the underlying
substitution-memory investigation remains in [TODO](todo.md).
