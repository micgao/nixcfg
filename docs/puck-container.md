# Running Puck in a container — design

Status: **built, and narrowed on 2026-11-07.** Stage 2 landed: Puck runs as the host
user `puck` (uid 1001), state under `/home/puck` (`/persist/var/lib/puck` since 2026-11-25,
[storage.md](storage.md#pucks-home)), server as a system unit. The container
is now a **tool sandbox entered only through `puck-shell`** — its server `Cmd` and the
`puck-container` wrapper were removed. Reasoning in "What changed, and why" below.

Original status line, kept for the record: *proposed, nothing built.* Written 2026-11-07 at
Michael's instruction ("we'll go with the container route"). The permission/uid detail is
deliberately kept out of his way: the rule for this document is that *if he has to
understand a mechanism to live with it, the mechanism is too clever.*

## What changed, and why (2026-11-07, after the first boot of stage 2)

The image used to start `letta server --backend local` against the same
`/home/puck/.letta` that the host system unit serves. On paper that was "a disposable
image running the same binary". In practice it was a **second Puck on the same state, with
a different identity**: the first conversation after the reboot was started through
`puck-shell`, ran as **uid 1001 in a user namespace whose inside-root mapped to host
1001**, could read the memory but not write `/home/puck`, and had a `Bash` tool that could
not `mkdtemp` even though `/tmp` existed and was `1777`.

Two lessons, both now encoded in the config:

1. **One server per state.** The host unit is the server. Anything else that opens the
   same `.letta` is a shadow, not a sandbox, and a shadow with a mangled uid is worse than
   nothing.
2. **A sandbox that cannot be trusted to be one should not look like one.** That
   conversation read the SSH private key through a tool call it should have been denied.
   If the container is to be a real boundary it needs the identity mapping fixed and
   proven; until then it is a shell with the same access Puck already has, and should be
   described that way rather than as isolation it does not provide.

## Why

Not mainly security. Three reasons, in the order they actually matter:

1. **Portability.** Puck's whole premise is that his state is the tokens. A container with `/home`
   bind-mounted out is the practical test: can the state move, and does the agent survive the move?
2. **Blast radius.** A compromised upstream service (the Muse/Tailscale case) reaches what Puck
   reaches. A separate network namespace means it reaches the container, not the LAN.
3. **A clean boundary to hang permissions on.** While Puck runs as `micgao`, every rule about his
   own memory is agreement-only. Once he runs as a different principal, the same rules become
   checkable. This is the precondition the whole constitution exercise identified (O-1).

The VM was considered and deferred: more isolation, more upkeep, and a hypervisor boundary is not
needed for what Michael is worried about. Recorded in the constitution repo's `OPEN.md`.

## The constraint this host imposes

`/` is recreated empty on every boot (see [storage.md](storage.md)). Anything outside `/home`,
`/nix`, `/persist` is lost. So:

- **A container's writable layer must not live in `/var/lib/...`** unless that path is persisted.
- **The obvious answer is to bind-mount Puck's state from `/home`** — which is where it already is
  (`~/.letta`). The container becomes disposable; the state does not.

That inverts the usual container story in a way that suits us: the image is cattle, the memory is the
pet.

## Proposed shape

```
nixos/ai/puck.nix            # container definition, bind mounts, network namespace
users/users.nix              # puck user + group membership (the only change Michael must read)
docs/features.md#puck        # what this is, in two paragraphs
```

- **Runtime: rootless podman.** Decided 2026-11-07 after checking the GPU option. nspawn was the
  first choice (no daemon, same unit model as the rest of the host), but it cannot use
  `hardware.nvidia-container-toolkit.enable`: that option generates **CDI specs**, which only OCI
  runtimes read. nspawn would need `/dev/nvidia*` and driver libraries bind-mounted by hand — exactly
  the kind of fiddly-outside-Nix arrangement that makes a system hard to repair. Rootless rather than
  rootful because `--userns=keep-id` keeps files in the bind mount owned by `micgao`, so the host-side
  `letta` can still read them; rootful podman would let the container write root-owned files into
  `~/.letta`. Rootless is also the endpoint stage 2 needs, so starting there avoids redoing it.
- **State:** bind-mounted from `/home/micgao/.letta` (or `/home/puck` later, see "the split" below).
- **Network:** its own namespace. Tailscale, if ever needed inside, is a node of the container, not
  of the host.
- **GPU:** `hardware.nvidia-container-toolkit.enable` for whisper and any local engine; the integrated
  AMD GPU is the fallback.
- **What runs inside:** `letta`, its cron/heartbeat, and the Herdr core if it follows. The mailbox
  stays outside (it is in Michael's vault), reached through a bind mount.

## The split that is NOT decided

Two possible endpoints, and they differ in how much Michael has to care:

- **Container only.** Puck stays `micgao` inside a namespace. Easy, keeps all file ownership as-is,
  and gets the network and blast-radius benefits. Does **not** make the constitution enforceable —
  uid 1000 inside is still uid 1000 outside through the bind mount.
- **Container + own user.** `puck` owns `/home/puck`, the container maps it in, and `micgao` is not
  it. That is what turns agreement rules into locks. More moving parts: ownership mapping on the bind
  mount, the vault needing group access, and the cron running as the right user.

**Recommendation: do the container first, then the user, as two rebuilds.** The first is reversible
and teaches us what breaks; the second is the one that changes what is possible. Doing both at once
makes a failure ambiguous.

## What must be true before this is called done

Each is a check that can fail:

1. Puck boots in the container, reads the same memory, and answers a letter.
2. The memory repo still syncs (the SSH key travels with the state).
3. A heartbeat fires on schedule, as the right user.
4. Killing the container and rebuilding it changes nothing about the memory.
5. The old host instance is **off**, not running in parallel — a move, not a copy.

## What Michael actually has to do

For the container-only stage: read `users.nix` and run `sudo nixos-rebuild switch --flake .`. That
is the whole ask. If it turns out to be more, the design is wrong.

## Open

- Persistence of the container's own writable layer, if anything outside the bind mounts must survive
  a reboot.
- Whether Herdr's core, the Telegram channel listener, and the `letta` systemd **user** service move
  inside or stay on the host talking to the container.
- Ownership mapping on the bind mount under the own-user stage (idmapped mounts, or matching uid/gid).
- Interaction with `ephemeral-root.nix` if the container needs `/persist` entries.
