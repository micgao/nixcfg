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

**`porch-chat` elevates the same way.** The client runs as puck and reads puck's own
`~/.config/puck-chat/env` and App Server token, so the token stays 0600 and no other
uid or group needs access to it. The binary comes from the `porch` flake input, which
is `git+file:` rather than `path:`: a `path:` input would copy the whole checkout,
including cargo's `target/`, and its hash would change on every local build. Because
of that, porch-gpui changes reach the system only once they are committed and
`nix flake update porch` has been run.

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

## One-way glass

`nixos/system/one-way-glass.nix` lets micgao read Puck's home without Puck
being able to read micgao's. The work is `pkgs/by-name/one-way-glass/`, a
Python script with its tests beside it (`nix run .#one-way-glass.tests`, as
puck); see [glue-law.md](glue-law.md). It runs at boot as `puck`, because only the owner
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

**Michael's local backend (added 2026-11-28).** `letta-server-micgao` runs the same server
shape under `User=micgao` on `127.0.0.1:4613`, serving his `~/.letta/lc-local-backend`
(Juniper's seat). Its resident server holds that root's cron lease, which is what fires
Juniper's heartbeat. Token at `~micgao/.config/letta-app-server-local/token`.

**Household server under micgao (prepared 2026-11-28, off).** `letta-household.nix`
can replace `letta-server` and `puck-listener` with `letta-server-household`: the same
port 4610, but run as micgao with its own `HOME`, so it cannot share Juniper's `~/.letta`.
The door and porch read the server's url, unit and token from `household.appServer`, so
one flag moves them all. The cutover, why the data is copied rather than moved, and
rollback are in [MIGRATION.md](../MIGRATION.md).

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
- **Reflection error swallowed** (`patch-reflection-error.mjs`, added 2026-11-27):
  automatic reflection is on for Juniper (`step-count`/25, merge `auto`) and has **never
  succeeded** — five launches, five `status=failed commitCount=0`, each dead 6–10 s after
  start, plus four skipped for a dirty parent. The reason is unrecoverable from any log
  because `recordReflectionConfigurationFailure` asks `classifyReflectionConfigurationError`
  to name the error, and on **no match** (not a provider/model/handle shape) it returns
  false without logging `params.error`. The string exists in-process and is dropped. The
  patch logs it under the `memory` debug prefix, so the next failure names itself instead
  of being re-derived from source. **It is a diagnostic, not a cure** — the cause is still
  unknown here, and the worker dies at start-up, before a model turn, so it is not a merge
  or dirty-guard loss (`status` has distinct values for those). Drop the patch if upstream
  ever logs the unclassified error; verify positively from the store path, same as
  deepseek-effort: the bundle must carry `PATCHED-BY-NIXCFG: reflection-error-logged`.
  Two things this does **not** explain, recorded so they are not mistaken for settled: the
  404 `Reflection config not found` preceding every run (a cloud-only lookup; the
  `isReflectionCutover` catch returns false and the launch proceeds, so it is adjacent,
  not causal) and the missing completion apology (`recordReflectionIntegrationRetry` owes
  `shouldNotify=true` for exactly this status, yet no "Tried to reflect" appears in any of
  Juniper's transcripts. The obvious suspect turned out to be **wrong, and is recorded wrong here
  on purpose**: `silentCompletion: true` feeds `shouldEmitCompletionNotification`
  (letta.js:248744-248745) for the *generic* subagent notification, but reflection's apology takes
  a separate path gated only by `shouldNotify` — `onCompletionMessage` at :453240 builds a
  `<task-notification>` and emits it to the **parent** conversation via
  `emitCanonicalMessageDelta(..., TO_SUBSCRIBERS)`. Addressed correctly, and `shouldNotify` is
  true for this status. What remains open is delivery: `TO_SUBSCRIBERS` is a live websocket
  route, so whether the message also lands in persisted history with nothing subscribed at that
  instant is untraced — and every reflection run fired inside a heartbeat whose client may not
  have been listening. Open, not solved.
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
micgao cannot read Puck's home. The tunnel it consumes is not declared in nixcfg and none of
its state lives in this repo (Michael, 2026-11-26: state out of nixcfg, period): it is
Puck's user unit `puck-slork-tunnel.service`, running as puck with his own household key to
the Pi's puck account — lanes get their own identity, and Michael's is not a tool
([id-migration-report-2026-11-26.md](id-migration-report-2026-11-26.md)). Its state file is
`/persist/puck/.config/pi-door/tunnel.env` (addresses, ports, key path). It connects
through the Pi's LAN address, where OpenSSH checks the key. The Pi's tailnet address is
served by Tailscale SSH, whose policy refuses puck, and Michael keeps that rule as it is on
purpose. The LAN address comes from DHCP: if it moves, the tunnel breaks — the env file is
the one place to fix it.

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
