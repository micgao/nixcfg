# REPORT: Puck's home to `/persist/puck` (branch `nova/puck-home-var-lib`)

> **Converted after the first draft of this report** (Nova, 2026-11-25 ~18:40 EST,
> at Michael's direction): the address is `/persist/var/lib/puck` directly — no
> persist entry, no bind. The conversion is commit `0628297` on this branch;
> Michael then flattened the address to `/persist/puck` (see the end).
> The body below describes the bind design as built and validated in `c9aae15`;
> the deltas are listed under "Conversion to /persist" at the end. The
> reference sweep, the cutover steps and the script inventory carry over
> unchanged, and `docs/storage.md` was rewritten to match.

Build-only work. Nothing was switched, booted, copied or moved. `/home/puck` was only
read (its ACL grants micgao `r-x`). `~/.ssh`, `~/.gnupg`, `~/.password-store` and
`~/.msmtprc` were deliberately **not** read.

## Commits

| Commit | Files | Stat |
| --- | --- | --- |
| `c9aae15` puck: move home to /var/lib/puck as a persist entry | 9 | +129 / −25 |
| (this commit) REPORT.md | 1 | this file only |

```
 docs/features.md                 | 12 +++----
 docs/puck-container.md           |  3 +-
 docs/storage.md                  | 73 ++++++++++++++++++++++++++++++++++++++++
 docs/todo.md                     |  8 +++++
 nixos/ai/letta.nix               |  7 ++--
 nixos/ai/puck-door.nix           | 14 ++++----
 nixos/ai/puck.nix                |  9 +++--
 nixos/storage/ephemeral-root.nix |  8 +++++
 nixos/system/users.nix           | 20 +++++++----
```

## What changed, per file, and why

- **`nixos/storage/ephemeral-root.nix`**: new `persist.directories` entry
  `/var/lib/puck`, `uid` inherited from `users.users.puck` (1001), `gid` from
  `users.groups.users` (100), mode `0700`. This is the same pattern as the
  `/srv/goodfellow/link` entry. The comment says the data is not copied by the entry.
- **`nixos/system/users.nix`**: `home = "/var/lib/puck"`, and **`createHome = false`**.
  - Under userborn, `createHome` does nothing but add a stage-2 tmpfiles rule
    (`systemd.tmpfiles.settings.home-directories`: `d <home> <homeMode> puck users`).
    I checked this in the pinned nixpkgs' `nixos/modules/services/system/userborn.nix`.
  - After `boot` + reboot, that rule would be harmless: the directory already exists
    as the initrd bind, and `d` only re-applies 0700/owner, which the initrd entry
    has already set.
  - The rule also runs on `switch`, though, and `switch` makes no initrd binds. It
    would create an empty `/var/lib/puck` on the wiped root. `puck-listener`
    (no `ConditionPathExists`) would then start a fresh Letta there, and the next
    boot would delete it.
  - With `createHome = false`, the same mistake fails loudly instead: `chdir` fails
    with 200/CHDIR, `letta-server` and the door jobs are skipped by their conditions,
    and `user@1001` can't create its home.
  - Owner and mode stay declared once, in the persist entry.
  - I also updated the existing isNormalUser comment, which said `/home/puck` "would
    not exist". The new comment is in the file's existing prose-with-dates style.
- **`nixos/ai/letta.nix`**:
  - `puckHome = config.users.users.puck.home`, used for the token file and for
    `letta-server`'s `ConditionPathExists`.
  - `puck-listener`'s `WorkingDirectory` changed from `"/home/puck"` to `"~"`, the
    form `letta-server` already uses. In a system unit, `~` means `User=`'s home,
    while `%h` would be root's.
- **`nixos/ai/puck-door.nix`**: takes `config`. `puckHome` comes from users.nix, and
  `doorDir`, `HOME`, `LETTA_LOCAL_BACKEND_DIR` and `PUCK_TOKEN_FILE` derive from it.
  I didn't use `%h` because these are system units (see the comment added there).
- **`nixos/ai/puck.nix`**: takes `config`; `puckHome = config.users.users.puck.home`.
  See the discrepancy below: this file is **imported and live**, not a draft.
- **`docs/storage.md`**:
  - New "What persists" row.
  - New section **"Puck's home"**: why `createHome` is off, and the ACL caveat.
  - New subsection **"Moving it from `/home/puck`"** with the operator cutover:
    1. live first rsync pass;
    2. quiesce (door timers and jobs, `letta-server`, `puck-listener`, `user@1001`,
       then `pgrep -u puck`);
    3. delta pass plus an itemized dry-run that must print nothing;
    4. fix absolute paths in the copy;
    5. `nixos-rebuild boot` + reboot;
    6. verify, plus a stale-writer check on the old home, and rollback.
- **`docs/features.md`**: the six live-operation mentions of `/home/puck/...` now say
  `/var/lib/puck/...`.
- **`docs/puck-container.md`**: status line notes the move. The 2026-11-07 history in
  the rest of the doc is left as history.
- **`docs/todo.md`**: "Retire `/home/puck`" (delete the fallback once the step-6
  check stays clean), plus a pointer to the script follow-up.

## Discrepancies with the brief (please read)

1. **`nixos/ai/puck.nix` is NOT a draft.**
   - Its header still says "DRAFT — proposed replacement for puck.nix. Not
     imported", but `nixos/configuration.nix` imports `./ai/puck.nix`, and it is the
     bubblewrap version (Michael's simplification, merged in `dbaadd8`).
   - So the `puckHome` change there ships with this branch.
   - I tested the new bwrap layout outside the sandbox with a fake home: `--tmpfs
     /home --dir /var/lib/puck`, a ro `.letta` bind and an rw `goodfellow-vault`
     bind. cwd and HOME were `/var/lib/puck`, `.letta` was read-only, the vault was
     writable, and nothing else of `/var/lib` was visible.
   - `--tmpfs /home` is now an unused empty mount. It's harmless and I left it alone.
   - The stale header and the stale `nixos/ai/README.md` (it still describes
     `puck.nix.simplified`, podman and CDI) are not mine to fix; flagging them.
2. **"Both existing homes are 0700" is not quite true live.**
   - `/home/puck` is `drwxr-x---+`, with an access ACL `user:micgao:r-x`
     (`mask::r-x`) and a matching default ACL.
   - The running system's tmpfiles rule is `d /home/puck 700 puck users`, and a
     `chmod 0700` on an ACL'd directory clears the mask. So the ACL must have been
     re-applied by hand after the 2026-11-24 boot (an inference).
   - After the move, the initrd entry sets 0700 at every boot, so the same thing
     happens. rsync `-A` carries the ACL, but it is masked until re-applied.
   - I kept `0700` per the brief and wrote the caveat in storage.md. **Uncertain:**
     whether Michael relies on reading puck's home as micgao. `~puck/.local/bin/slork`
     says "Talk to Slork from a terminal on Michael's desktop" and reads
     `/home/puck/slork-door`.
   - Making it declarative would take an initrd tmpfiles `a+` rule. That's not done;
     it's a decision for Michael.
3. **`result` is a tracked symlink** (it points at a vps-beauharnois system). I built
   with `--no-link` so it stays untouched.
4. **`nix fmt` rewrites `nixos/vps-beauharnois/configuration.nix`**, which HEAD
   `a202d0b` left unformatted. I reverted that change; it's not part of my commits.

## Every `/home/puck` in the repo, and what I did

| Location | Action |
| --- | --- |
| `nixos/system/users.nix:24,45` | changed (comment rewritten; `home`) |
| `nixos/ai/letta.nix:23,58,99` | derived from `users.users.puck.home`; listener `WorkingDirectory="~"` |
| `nixos/ai/puck-door.nix:2,5,22,24,27` | derived from `users.users.puck.home` |
| `nixos/ai/puck.nix:16` | derived from `users.users.puck.home` (live, see above) |
| `docs/features.md:66,100,112,156,166,176` | updated to `/var/lib/puck` |
| `docs/puck-container.md:4` | status note added |
| `docs/puck-container.md:16,20,77,92` | **left**: dated 2026-11-07 history |
| `SIMPLIFY-NOTES.md:123` | **left**: a dated proposal. Its `rm -rf /home/puck/.local/share/containers` would now hit the *fallback*; the 1.7 GB of podman storage is in the copy too, under `/var/lib/puck` |
| `REVIEW-BRIEF-adaptive.md:3,30` | **left**: an old review brief |
| `nixos/pi/configuration.nix`, `nixos/vps-beauharnois/configuration.nix` | **left**: different hosts with their own `puck` user; no `/home/puck` literal |
| `nixos/search/letta-history-index.nix` | no change needed: user unit with `%h/.letta/search/refresh.sh`, which follows the home |

After the change, `grep -rn /home/puck nixos/` matches only the dated users.nix comment.

## Validation (exact commands, outcomes)

The nix commands ran outside the Claude sandbox (it blocks the nix-daemon socket) with
`XDG_CACHE_HOME` pointed at a temp dir.

1. `nix fmt -- --ci`: my files were clean. It reformatted the unrelated vps file
   (reverted, see above).
2. `nix build --no-link --print-out-paths .#nixosConfigurations.XDDD.config.system.build.toplevel`:
   **success**, `/nix/store/vb7i08ygw0ics271akxzivfpyqi2xlk3-nixos-system-XDDD-26.11.20261121.2786a2a`.
3. `nix flake check`: **"all checks passed!"**, exit 0 (XDDD, pi and vps-beauharnois
   all evaluate).
4. **passwd source.** userborn writes `/persist/userborn/passwd` at boot from
   `userborn.json`, so there is no built `etc/passwd`. In the built
   `userborn.service`'s `/nix/store/r2nydywz…-userborn.json`:
   `{"name":"puck","uid":1001,"group":"users","home":"/var/lib/puck","isNormal":true}`.
   For comparison, the live `/persist/userborn/passwd` still says `puck:x:1001:100::/home/puck:…`.
5. **Built initrd.** I unpacked it (microcode cpio + zstd cpio at offset 307200):
   - `etc/tmpfiles.d/persist.conf`: `'d' '/sysroot/persist/var/lib/puck' '0700' '1001' '100' '-'`
   - `etc/systemd/system/sysroot-var-lib-puck.mount`: `What=/sysroot/persist/var/lib/puck`,
     `Where=/sysroot/var/lib/puck`, `Options=bind,x-initrd.mount`,
     `After=systemd-tmpfiles-setup-sysroot.service`, plus
     `initrd.target.requires/sysroot-var-lib-puck.mount`.
6. **Built stage-2 tmpfiles.** The `d /home/puck 700 puck users` rule is gone, and
   there is no home rule for `/var/lib/puck` (createHome off).
7. **Built units.**
   - `letta-server`: `ConditionPathExists=/var/lib/puck/.letta/settings.json`,
     `--ws-token-file /var/lib/puck/.config/letta-app-server/token`; the token
     script also uses `/var/lib/puck/...`.
   - `puck-listener`: `WorkingDirectory=~`.
   - `puck-heartbeat`: `HOME`, `LETTA_LOCAL_BACKEND_DIR`, `PUCK_TOKEN_FILE`,
     `ExecStart` and `WorkingDirectory` all under `/var/lib/puck`.
   - `grep -Rl /home/puck $S/etc/systemd $S/etc/tmpfiles.d`: no matches.
8. **puck-shell** (`$S/sw/bin/puck-shell`): binds `/var/lib/puck/.letta` and
   `/var/lib/puck/goodfellow-vault`; the only `/home` left is `--tmpfs /home`.

## Runtime state inside the home with absolute paths (NOT edited, for step 4 of the cutover)

`%h`/`$HOME`-based things follow the home automatically. User units run under
`user@1001`, whose `%h` becomes `/var/lib/puck`. These are the unit files using `%h`:
`puck-health`, `puck-rounds`, `roundtable-watch`, `succession-sync`, `probe-serving`,
`goodfellow`.

The items below hard-code `/home/puck`. Because the old home stays in place, they
**won't fail. They will silently read or write the stale copy.**

**Highest risk (split state):**

- `.letta/settings.local.json`: backend `local:/home/puck/.letta/lc-local-backend`.
  `.letta/settings.json` has 143 occurrences of the same path.
  - **Uncertain** how letta uses these, but if it honours them, Puck's live backend
    and memory would stay on the old copy.
- `.config/systemd/user/aven-daemon.service` (enabled): `--db /home/puck/.local/state/aven/db.sqlite`.
- `.config/aven/config.yaml:31`: `/home/puck/.letta`.
- `.config/isyncrc:27`: maildir `Path /home/puck/.local/share/mail/puckgao/`.
- `.config/qmd/index.yml:3,6`: collections at `/home/puck/.letta/search/history` and
  the memory repo, so search would index the stale copy.
- `.config/porch-chat/slork-env`: `PUCK_TOKEN_FILE`, `PORCH_CHAT_STATE` and
  `PORCH_CHAT_REGISTRY` all under `/home/puck`.
- `.config/puck-chat/env`: `PUCK_TOKEN_FILE=/home/puck/.config/letta-app-server/token`.
  The unit is retired as of 2026-11-22 and not enabled.

**Executables and units:**

- `.config/systemd/user/protonmail-bridge.service` (enabled):
  `ExecStart=/home/puck/.local/bin/protonmail-cli`, plus a `PATH` with
  `/home/puck/.local/state/nix/profiles/profile/bin`.
  `.local/bin/protonmail-cli` exports the same `PATH`.
- `bin/talk` → `/home/puck/puck-door/talk.mjs`.
- `bin/slork-chat` → `/home/puck/.config/porch-chat/slork-env` and `/home/puck/.local/bin/porch-chat`.
- `.local/bin/slork` → `DOOR=/home/puck/slork-door/talk.mjs`.
- `slork-door/talk.mjs` (`:11` import of `/home/puck/slork-door/node_modules/...`,
  `:18` token `/home/puck/.config/slork/app-server.token`),
  `slork-door/probe.mjs:4` and `slork-heartbeat/turn.mjs:29`.
- `.letta/mods/statusline.tsx:18` and the compiled `.letta/mod-cache/*.mjs`.

**Symlinks with absolute targets:**

- `.local/state/nix/profile` → `/home/puck/.local/state/nix/profiles/profile`.
- The 7 `.config/systemd/user/{default,timers}.target.wants/*` symlinks →
  `/home/puck/.config/systemd/user/*`. **Uncertain** whether systemd cares about the
  target once the old copy is gone; it enables by name.
- `.local/state/crew/codex/auth.json` → `/home/puck/.codex/auth.json` and
  `.local/state/crew/claude/.credentials.json` → `/home/puck/.claude/.credentials.json`.
  These are credentials, so they would read the stale copy.
- `.claude/plugins/cache/nolabs-ai/nono/1.0.0` → `/home/puck/.config/nono/...`.

**Tooling state:**

- `.claude/plugins/{installed_plugins,known_marketplaces}.json`, `.claude/.claude.json`
  (projects keyed by path), and `.config/nono/packages/lockfile.json`.
- Git worktree back-pointers in the memory repo:
  `.letta/lc-local-backend/memfs/agent-local-6e7b…/memory/.git/worktrees/*/gitdir`
  (4) point at `/home/puck/...`. Run `git worktree repair` in the copy.
- **Nix GC roots.** `/nix/var/nix/gcroots/auto` has 7 roots into `/home/puck` (the
  profile-1/2/3 links, the memory repo's `result` and `.direnv` links, a flake
  registry). The copies aren't registered as roots. Once `/home/puck` is deleted,
  puck's nix profile (`pass`/`gpg` for protonmail) becomes collectable unless it is
  re-registered. Doing anything with the profile from the new home re-creates the
  root.

**History, leave alone:**

- `.letta/lc-local-backend` conversations and memfs text, `.letta/search/history`,
  `.letta/state`, `.letta/logs`, `sessions.jsonl` and settings `.bak` files.
- `.local/state/{puck-door,nono,corridor-watch,herdr-core}`.
- `.codex`, `.grok`, `.gemini`, `.fly` and `.claude/{history,backups,tmp}`.
- `bench-work`, `smoke-*`, `hometest`, `nixcfg-*` clones, `v3-patches` and `puck-door`
  review docs.

The full list was 1,346 files (`grep -rIl /home/puck`, excluding caches, node_modules
and the secret directories).

**Also:** `bin/talk` and the `goodfellow` and `puck-chat` (retired) user units pin
`/nix/store/3kfmdqn7…-nodejs-24.22.2`, and `.local/bin/slork` pins the same node
build. None of them has a GC root of its own. This has nothing
to do with the move, but they break on a GC.

## Inventory: `~/bin` and `~/.local/bin` (report only; nothing touched)

| Script | Kind | Run by (puck's units/timers) | Referenced from |
| --- | --- | --- | --- |
| `bin/succession-sync.sh` | bash | `succession-sync.service` (`%h/bin/...`), via `succession-sync.timer`, hourly, enabled | memory `runtime.md`, `household/nova-agency.md`; nothing in the repo |
| `bin/talk` | bash → `node …/puck-door/talk.mjs` | none | memory `operations/door/puck-door.md`, `runtime-architecture-decision.md`, `archive/household-tui.md` |
| `bin/slork-chat` | bash → `porch-chat` with the slork env | none | nothing found |
| `.local/bin/puck-rounds` | bash, ~21 KB | `puck-rounds.service`/`.timer`, hourly, enabled | **`puck-door/prompts/heartbeat.md`** (the prompt the repo's `puck-heartbeat` unit runs), plus ~10 memory files. Calls `$HOME/.letta/search/refresh.sh` and micgao's profile `qmd` |
| `.local/bin/puck-health` | bash | `puck-health.service`/`.timer`, Sundays 10:00, enabled | memory `household/house-infrastructure.md`. Runs `/etc/profiles/per-user/micgao/bin/letta` |
| `.local/bin/roundtable-watch` | bash, long-running | `roundtable-watch.service`, enabled, Restart=always | memory `operations/channels/*` |
| `.local/bin/roundtable-state` | bash | called by roundtable-watch (`$HOME/.local/bin/...`) | memory roundtable-watch.md |
| `.local/bin/roundtable-ping` | bash | called by roundtable-watch | memory roundtable-watch.md |
| `.local/bin/corridor-state` | bash | called by roundtable-watch | memory `channels.md` |
| `.local/bin/knock-wake` | bash, runs `letta -p` | called by roundtable-watch | memory `house-infrastructure.md` |
| `.local/bin/protonmail-cli` | sh wrapper for `protonmail-bridge` | `protonmail-bridge.service`, enabled, **absolute path** | memory `operations/channels/mail.md` |
| `.local/bin/porch-chat` | ELF binary, 1.8 MB, hand-built | called by `bin/slork-chat` | memory `projects/front-door-rust-tui.md`. **Uncertain** source, probably `/srv/goodfellow/repos/porch` |
| `.local/bin/slork` | bash → `node /home/puck/slork-door/talk.mjs` | none | memory `household/slork-on-pi.md`, `archive/slork-provider-switch.md` |
| `.local/bin/porch-chat.bak` | older ELF (differs at byte 180705) | none | nothing found |
| `.local/bin/puck-rounds.bak-door-retire` | old copy of puck-rounds | none | nothing found |

Nothing in the repo references any of these by name.

Related but not asked for: `.letta/search/refresh.sh` is run by the repo's own
`letta-history-index` user unit (`%h/...`). `.letta/bin/{calltime,fd}` and
`.letta/scripts/*` are also hand-placed.

## Not checked, or uncertain

- **Not run live:** the cutover itself (rsync, quiesce, boot), the `switch`-failure
  reasoning for `createHome = false`, and shutdown ordering of the new bind.
  `/var/lib/tailscale` and `/root` use the same pattern and work.
- **Not read:** `~/.ssh` (`config` may name `IdentityFile /home/puck/...`), `~/.gnupg`,
  `~/.password-store`, `~/.msmtprc`, `/home/micgao` (does micgao's shell, PATH or
  tooling use `~puck/bin` or `/home/puck`?), `/srv/goodfellow/**`, and the Pi/VPS side
  (does anything there reach `/home/puck` over ssh?).
- **Risk if `boot` comes before the copy:** if the new generation boots before step 1
  or 3, the initrd creates an empty `/persist/var/lib/puck`, and `puck-listener` (no
  `ConditionPathExists`) starts a fresh Letta in it, *persistently*.
  - The doc orders the steps to avoid this.
  - Adding `ConditionPathExists=${puckHome}/.letta/settings.json` to `puck-listener`,
    as `letta-server` has, would close the gap. I didn't add it; it's beyond the
    brief's scope.
- The step-6 `find -newermt` check sees writers only, as the doc now says.

## Conversion to /persist (Nova, at Michael's direction)

Michael weighed the canonical `/var/lib/puck` address against pointing the
runtime straight at the storage and chose the storage: `/persist` is mounted
in the initrd and never wiped, so the bind was machinery without a payoff.

Deltas from `c9aae15`:

- `nixos/system/users.nix`: `home = "/persist/var/lib/puck"`; comment rewritten.
  `createHome` stays `false` — the cutover copy creates the directory with the
  old home's owner, mode and ACLs, and a stage-2 tmpfiles rule must not
  conjure an empty home on a `switch` made before the copy.
- `nixos/storage/ephemeral-root.nix`: the `/var/lib/puck` persist entry is
  removed (8 lines). Nothing else in the file changes.
- Docs: every `/var/lib/puck` literal became `/persist/var/lib/puck`
  (features.md, puck-container.md, todo.md); storage.md's "Puck's home"
  section rewritten — no mode re-assertion at boot, ACLs persist as copied,
  the step-6 check now reads `findmnt -T /persist/var/lib/puck`.

Validation of the conversion:

1. `nix build --no-link --print-out-paths .#nixosConfigurations.XDDD.config.system.build.toplevel`:
   **success**, `/nix/store/8z56alnfvsc9sr2fd8xmlsvjn4s1biam-nixos-system-XDDD-26.11.20261121.2786a2a`.
2. The built `userborn.json` carries
   `{"home":"/persist/var/lib/puck","name":"puck","uid":1001,"group":"users","isNormal":true}`.
3. `nix fmt -- --ci` flags only the pre-existing formatting of
   `nixos/vps-beauharnois/configuration.nix` (the same unrelated file noted in
   the first validation); its formatter change was reverted, not committed.

### Review addendum (Nova)

Two notes from reviewing the conversion against the "Not checked" risks above:

- The boot-before-copy hazard changes shape under `/persist`, for the better.
  With no persist entry, nothing creates `/persist/var/lib/puck` at boot: if
  the new generation boots before the copy, the home simply does not exist
  and puck's units fail loudly on their working directory instead of a fresh
  Letta starting in an initrd-created empty home. The `ConditionPathExists`
  suggestion stands as belt-and-braces, not as a fix for a live hazard.
- The cutover grep in `docs/storage.md` step 4 now also covers `.ssh` (its
  `config` may name `IdentityFile /home/puck/...` paths), which the first
  draft's list missed.

## Final address: /persist/puck (Nova, at Michael's direction)

Michael's follow-up: if the runtime points at the storage anyway, the
`var/lib` mirror tail earns nothing — Puck lives flat under `/persist`,
beside `userborn` and `sops-nix`, which already sit there directly.
`users.users.puck.home = "/persist/puck"`; every doc literal and the
cutover copy target in `docs/storage.md` updated to match. Nothing in the
reference sweep depends on the path's shape (units read
`users.users.puck.home`).

Validation: XDDD toplevel builds
(`/nix/store/b41sazlj6wpys4yk6cnxbhr46qb3fya4-nixos-system-XDDD-26.11.20261121.2786a2a`);
the built `userborn.json` carries `{"home":"/persist/puck","name":"puck","uid":1001}`.
