# Pi identity migration — report, 2026-11-26

Ordered by Michael 2026-11-25 17:28 EST ("Fix it then"); finished by the `id-migration` worker
on branch `puck/pi-identity-migration`. Status lines are updated as each step runs.

## Step 1 — declared vs live

### The headline: the spec's premise is wrong

The spec says Puck's household key is authorized in micgao's `authorized_keys` on the Pi and that
revoking it closes the hole. **It is not, and it would not.** Evidence (read-only probes, 13:05–13:12 EST):

- micgao's live `~/.ssh/authorized_keys` on the Pi has exactly one key, `micgao@pm.me`
  (SHA256:0/GauX3Z…). A backup beside it, `authorized_keys.bak-20261125-pre-puck-removal`
  (17:43 on the 25th, so the predecessor's work), also holds `puck-memfs`. That is the key the
  predecessor removed. The household key (SHA256:rbYlUg4I…) is in neither file.
- Port 22 on the Pi's tailnet address (100.96.39.105) is answered by **Tailscale SSH**, not
  OpenSSH (`remote software version Tailscale`; Pi prefs `"RunSSH": true`). Login succeeds with
  **no key at all**: `ssh -o PubkeyAuthentication=no … micgao@100.96.39.105` →
  `Authenticated … using "none"`, `whoami` = micgao. tailscaled's journal:
  `access granted to tagged-devices as ssh-user "micgao"`, `ts_user=tagged-devices node=xddd…`,
  `--remote-user=tag:nixos-desktop`.
- The tailnet ACL lets `tag:nixos-desktop` (XDDD, the whole machine) reach `tag:pi` **as micgao
  only**: `puck@`, `root@` and `slork@` on 100.96.39.105 → `Connection closed by … port 22`.
- micgao on the Pi has `NOPASSWD: ALL` (`/etc/sudoers.d/010-puck-nopasswd`; despite its name
  the file grants micgao, not puck).

So the real flaw: **every account on XDDD (micgao, puck, nova, slork, any process) can become
micgao with root on the Pi.** Keys play no part. The fix lives in the tailnet policy, which is
Michael's admin console, or in the Pi's Tailscale SSH setting. See "What remains for Michael".

### The Pi is not NixOS

- Live: `Debian GNU/Linux 13 (trixie)`, no `nixos-rebuild`. `nixos/pi/README.md` already says so
  (NixOS install abandoned in early November). `nixosConfigurations.pi` is a declared but
  **never-deployed** config.
- So steps 3 and 4 as written ("declaratively in nixcfg", "nixos-rebuild switch on the Pi")
  cannot happen. `docs/storage.md`'s ephemeral root applies to XDDD only; the Pi's root is a
  plain Debian root, and its existing users are hand-made with `useradd`. Per the spec's
  fallback ("follow its existing users' pattern"), Pi-side changes are made by hand. The declared
  config is updated to match so the record doesn't lie.

### Declared state (nixcfg, main @ 63f7214)

- `nixos/pi/configuration.nix`: declares `users.users.puck` (wheel, networkmanager) with an
  **empty** `authorizedKeys` list. **No micgao user is declared**, so micgao's
  `authorized_keys` is not declared anywhere in nixcfg. No sudo rules, no Tailscale.
- `nixos/ai/slork-chat.nix`: system service `slork-tunnel`, `User = "micgao"`, ssh `-L
  127.0.0.1:4611:100.96.39.105:4610 micgao@100.96.39.105`, no `-i` (it works anyway because of
  the ACL above).
- `docs/storage.md` on main has an **unresolved merge conflict** (lines 98–102, `HEAD` vs
  `puck/slork-chat`). It predates this work and is resolved on this branch by keeping both rows.

### Live state, Pi side

- `puck` user exists: uid 1002, primary group `puck`, home `/home/puck` (created 2026-11-09),
  no `~/.ssh`, no sudo.
- Relay secret files: `/etc/household-relay/env` and `/etc/household-relay/config.json`, both
  `0600 slork:slork`. `jq` and `curl` are installed.
- OpenSSH (`sshd`) listens on 0.0.0.0:22 with key-only auth (`PasswordAuthentication no`,
  `AuthorizedKeysFile .ssh/authorized_keys .ssh/authorized_keys2`). On the tailnet address,
  Tailscale SSH sits in front of it. It is reachable directly only on the LAN (wlan0 10.37.1.129).
- Host key is the same through either door (ED25519 SHA256:vA97dC/F…), so XDDD's
  `known_hosts` entry stays valid if Tailscale SSH is turned off.

### Live state, XDDD side: every lane that reaches the Pi as micgao

All are hand-maintained in `/persist/puck`; none is declared in nixcfg.

| Lane | File | What it runs on the Pi |
| --- | --- | --- |
| Alarm wire (rounds) | `~/.local/bin/puck-rounds` `relay_send()` | `sudo -n bash -c '. /etc/household-relay/env; jq … config.json; curl … sendMessage'` |
| Alarm wire (weekly health) | `~/.local/bin/puck-health` | same command, `PI=micgao@100.96.39.105` |
| Slork tunnel (user unit) | `~/.config/systemd/user/puck-slork-tunnel.service` | `ssh -N -L 127.0.0.1:4611:100.96.39.105:4610 micgao@…` |
| Succession sync | `~/bin/succession-sync.sh` (+ `succession-sync.{service,timer}`) | `sudo -n -u slork git-receive-pack`, `sudo -n -u slork sh -c 'cat > /var/lib/slork/succession-thread.md'` |

The alarm wire today runs **an arbitrary root shell** (`sudo bash -c`). Its secret needs come to
exactly two reads, `/etc/household-relay/env` and `/etc/household-relay/config.json`. Those are
the "two relay reads" the narrowed sudo grants. Yesterday's spec wording ("Slork's server unit,
agent directory, and token") matches no script on this box. The scripts read only these two files.
The succession-sync lane is **not** in the spec, and its `sudo -u slork` needs are beyond the
two reads. See Deviations.

## Step 2 — XDDD side (branch)

**Done on the branch, not deployed** (deploying it is Michael's rebuild).

- `nixos/ai/slork-chat.nix` `slork-tunnel`: `User = "puck"`, target `puck@100.96.39.105`,
  `-i /persist/puck/.ssh/puck_household_ed25519`. Same `-L 127.0.0.1:4611:100.96.39.105:4610`
  and the same options, plus `-o IdentitiesOnly=yes` so only that key is offered. The comment
  now says it runs as puck. The retirement of `puck-slork-tunnel.service` at switchover still
  stands. `docs/features.md#slork-chat` is updated to match.
- Build: `nix build …XDDD…toplevel` **fails on main too**, for an unrelated reason: the
  `porch` local-path input's lock hash is stale (`NAR hash mismatch in input
  'path:/srv/goodfellow/repos/porch-gpui…'`). With `--override-input porch
  path:/srv/goodfellow/repos/porch-gpui` the branch builds:
  `/nix/store/g6nb8n5mw6cdvidjvngkjr7zqxxc984i-nixos-system-XDDD-26.11.20261122.619c39f`. I did
  not bump `flake.lock`. That pulls in whatever porch-gpui holds now and is a separate
  decision (`nix flake update porch`). Evaluated `ExecStart`:
  `…/bin/ssh -N -o BatchMode=yes -o IdentitiesOnly=yes -i /persist/puck/.ssh/puck_household_ed25519 -o ServerAliveInterval=30 -o ServerAliveCountMax=3 -o ExitOnForwardFailure=yes -L 127.0.0.1:4611:100.96.39.105:4610 puck@100.96.39.105`.
- **Alarm wire: hand-maintained in `/persist/puck`, so fixed in place, and live now.**
  - New `~/.local/bin/pi-relay-send` is the one place the wire lives. It runs as `puck@pi`
    with the household key and never falls back to micgao. It uses only the two sudo reads,
    and the token goes to `curl -K -` on stdin, never into argv (the old command had it in
    `curl`'s argv as root). It checks Telegram's `ok` instead of trusting any HTTP reply.
    `--check` calls `getMe` and sends nothing.
    It tries the tailnet address first and then the LAN door `10.37.1.129` (OpenSSH, pinned to
    the Pi's host key via `HostKeyAlias`). It falls through only when ssh exits 255, so a
    message is never sent twice. Once Michael changes the tailnet (below), the tailnet try
    starts working by itself.
  - `~/.local/bin/puck-rounds` `relay_send()` and `~/.local/bin/puck-health` now call it.
    The `PI=micgao@…` variable and the `sudo bash -c` root shell are gone.
    Backups: `*.bak-20261126-pre-id-migration`.
  - Verified: `pi-relay-send --check` → rc 0 (ssh as puck, both reads, token valid). Ran
    `relay_send` through the same shape with `--check` → ok. `bash -n` clean on both scripts.
    **No real message was sent to Telegram**, to avoid pinging the group for a test.
- Not rehomed in place: `~/.config/systemd/user/puck-slork-tunnel.service` (still
  `micgao@100.96.39.105`, **disabled and inactive**). It retires at Michael's switch, and an
  `-L` tunnel can't fall back between doors the way the wire does.

## Step 3 — Pi side

The Pi is Debian, so nothing can be "declared" for it. Done **by hand on the live box** (micgao
bootstrap sudo, 13:12 EST), and mirrored into the never-deployed `nixosConfigurations.pi` so
the record matches.

Live:

- `puck` already existed (uid 1002, group `puck`, `/home/puck`, from 2026-11-09). No new account.
- `/home/puck/.ssh/authorized_keys` (`0600 puck:puck`, dir `0700`): **only** the household key,
  SHA256:rbYlUg4IBGJAwo17cy4pHdivjMQH8x6g1B65aK5W3W4 `puck@XDDD household deploy`.
- `/etc/sudoers.d/020-puck-relay-reads` (`0440 root:root`, `visudo -c` clean):
  `puck ALL=(root) NOPASSWD: /usr/bin/cat /etc/household-relay/env, /usr/bin/cat /etc/household-relay/config.json`.
  `sudo -l -U puck` lists exactly those two.

Declared (`nixos/pi/configuration.nix`): `puck` loses `wheel` and `networkmanager` and gets the
household key as its only key. A `security.sudo.extraRules` entry grants the same two `cat`s
(`${pkgs.coreutils}/bin/cat`). This evaluates: the rendered rule is checked, and the toplevel
drvPath is `/nix/store/zdks771b…-nixos-system-pi-….drv`.
**micgao's `authorized_keys` is not declared in nixcfg** (no micgao user in the Pi config),
so there was no declarative edit to plan.

## Step 4 — deploy and verify puck

- No `nixos-rebuild` (no NixOS on the Pi). The deploy is the hand changes in step 3.
- **Spec command fails, by policy:**
  `ssh -o BatchMode=yes -i …/puck_household_ed25519 puck@100.96.39.105 true` →
  `tailscale: tailnet policy does not permit you to SSH as user "puck"` /
  `Connection closed by 100.96.39.105 port 22`, exit 255.
- **Same login through OpenSSH, where the key is what decides:**
  `ssh -o BatchMode=yes -o IdentitiesOnly=yes -i …/puck_household_ed25519 -o HostKeyAlias=100.96.39.105 puck@10.37.1.129`
  → `whoami=puck`, exit 0. Without the key → `Permission denied (publickey)`.
- Narrowed sudo, as puck on the Pi (contents never printed):
  - allowed: `sudo -n /usr/bin/cat /etc/household-relay/env` → rc 0 (66 bytes);
    `sudo -n cat /etc/household-relay/config.json` → rc 0 (`allowedChat` present).
  - denied (rc 1 each): `true`, `id`, `cat /etc/shadow`, `cat /etc/household-relay/env /etc/shadow`,
    `cat /etc/household-relay/../shadow`, `bash -c true`, `-u slork true`,
    `-u slork cat /etc/household-relay/env`, `tee /etc/household-relay/env`, `-s`, `-i`,
    `ls /etc/household-relay`.

## Step 5 — revoke: STUCK (needs Michael)

- Key level: **already done, nothing left to remove.** The household key isn't in micgao's
  `authorized_keys`, and the predecessor removed `puck-memfs` on 2026-11-25 17:43. Through
  OpenSSH, micgao with the household key, or with no key, gets `Permission denied (publickey)`.
- The real door is the **tailnet SSH policy** (`tag:nixos-desktop` → `tag:pi` as `micgao`,
  action accept, no key), served by Tailscale SSH on the Pi. I stopped here and did not change
  it, because:
  - the policy is in Michael's Tailscale admin console, which I don't have and shouldn't;
  - the Pi-side alternative, `tailscale set --ssh=false`, removes Tailscale SSH for **every**
    device Michael uses to reach the Pi. Whether his phone or laptop hold the `micgao@pm.me`
    key for OpenSSH is unknown. It would also destroy the bootstrap sudo I'd need to undo it.
    That's his call, and the spec scoped revocation to `authorized_keys`.

## Step 6 — the failure that should be: NOT YET

Run 2026-11-26 13:14:33 EST from XDDD as puck:

```
$ ssh -o BatchMode=yes -o ConnectTimeout=5 micgao@100.96.39.105 true
exit=0            # still succeeds, through Tailscale SSH, no key needed
```

Over the key-checked door the failure is already real:

```
$ ssh -o BatchMode=yes -o ConnectTimeout=5 -o IdentitiesOnly=yes -i /persist/puck/.ssh/puck_household_ed25519 -o HostKeyAlias=100.96.39.105 micgao@10.37.1.129 true
micgao@10.37.1.129: Permission denied (publickey).
exit=255
```

Puck re-check: tailnet `puck@100.96.39.105` → refused by policy (as above); OpenSSH
`puck@10.37.1.129` → `whoami=puck`, exit 0.

## What remains for Michael

1. **Close the tailnet door** (this is what makes step 6 fail). Pick one:
   - **Recommended:** in the tailnet policy, delete the `ssh` rule that lets
     `tag:nixos-desktop` reach `tag:pi` as `micgao`, then turn off Tailscale SSH on the Pi
     (`sudo tailscale set --ssh=false` there) so port 22 on 100.96.39.105 reaches OpenSSH,
     where each identity is its own key. First check that the devices you use to reach the Pi
     hold `micgao@pm.me` (the only key in your `authorized_keys`), and that the tailnet
     network rules allow XDDD → `tag:pi:22`.
   - Lighter: change that rule's `users` from `["micgao"]` to `["puck"]` and keep Tailscale SSH.
     Every XDDD account then lands as puck, which has only the two reads. That's narrow, but
     identity is still per-machine, not per-key.

   Then rerun: `ssh -o BatchMode=yes -o ConnectTimeout=5 micgao@100.96.39.105 true` must fail,
   and `ssh -o BatchMode=yes -i /persist/puck/.ssh/puck_household_ed25519 puck@100.96.39.105 'whoami'`
   must print `puck`.
2. **After 1**, rebuild XDDD from this branch: `sudo nixos-rebuild switch --flake .` (the
   tunnel targets the tailnet address, so before 1 it would just restart-loop). If `porch`'s
   lock is still stale, run `nix flake update porch` first.
   Before the switch, as puck: `systemctl --user disable --now puck-slork-tunnel`.
3. **Retiring at that switch**, all hand-maintained in `/persist/puck`:
   - `~/.config/systemd/user/puck-slork-tunnel.service`: replaced by the declared `slork-tunnel`.
   - `~/.local/bin/porch-chat` (+ `porch-chat.bak`), a hand-copied 1.8 MB binary: the declared
     `porch-chat` in `environment.systemPackages` replaces it.
   - `~/bin/slork-chat`: the binary it calls is superseded, but it points at Puck's own env file
     (`~/.config/porch-chat/slork-env`), not the declared `/etc/slork-chat/env` (micgao's
     client). Retire it only if Puck should use the declared client. Otherwise repoint it at
     the declared `porch-chat` and keep it.
   - Still hand-maintained after the switch, **not** retired by it: `~/.local/bin/pi-relay-send`,
     `puck-rounds`, `puck-health` (alarm wire), `~/bin/succession-sync.sh`.
4. **Succession sync still runs as micgao** (`~/bin/succession-sync.sh`: `git push
   --receive-pack="sudo -n -u slork git-receive-pack" ssh://micgao@100.96.39.105/…` and
   `sudo -n -u slork sh -c 'cat > /var/lib/slork/succession-thread.md'`). It isn't in this
   spec, and it needs to write as slork, which is beyond the two reads. **It breaks when the
   door closes.** It needs your call: e.g. a `succession` group on the Pi owning
   `/var/lib/slork/succession.git`, with puck in it. Its timer is enabled but inactive.
5. Optional: `/etc/sudoers.d/010-puck-nopasswd` on the Pi grants **micgao** `NOPASSWD: ALL`
   despite its name. Rename it, and decide whether you want passwordless sudo at all once
   nothing automated uses your account.

## Deviations from the spec, with reasons

- **No declarative Pi deploy or `nixos-rebuild` on the Pi:** it runs Debian. Pi changes were
  made by hand (the spec's "existing users' pattern"), and the undeployed NixOS config was
  updated to match.
- **No `puck` account created:** it already existed (2026-11-09).
- **Step 5 not completed:** the access is a tailnet policy, not a key. Changing it is
  Michael's (see above).
- **Step 6 does not fail yet:** a consequence of step 5.
- **Alarm wire uses a LAN fallback** (`10.37.1.129`), so it works as puck before the tailnet
  change instead of dying or staying on micgao. It's a DHCP address on the house LAN; once the
  tailnet admits puck (or Tailscale SSH is off), the tailnet try wins and the fallback is
  only a spare.
- **Sudo runs as root, not slork**, although the files are `slork`-owned: it's the same narrow
  grant (only `cat` of two fixed paths), and it matches the declared config, which has no
  slork user.
- **`-o IdentitiesOnly=yes` added** to the tunnel, so only the household key is offered.
- **Fixed in passing:** the unresolved merge conflict in `docs/storage.md` (kept both rows).
- **Not done:** `flake.lock` bump for the stale `porch` hash (see step 2).

## Addendum — 2026-11-26, ~13:30 EST

### Michael on the tailnet rule: it stays

Michael, on the `tag:nixos-desktop` → `tag:pi` as `micgao` Tailscale SSH rule: "I know about
it... left it as is". It's intentional and stays. So the spec's step-6 test
(`ssh … micgao@100.96.39.105 true` must fail) **will never pass at the tailnet door**, and that
is by his decision, not an open item. Item 1 of "What remains for Michael" is withdrawn. What
the migration can and does guarantee is that **no Puck lane uses that route**.

### Tunnel retargeted to the LAN door

`slork-tunnel` (`nixos/ai/slork-chat.nix`) now targets `puck@10.37.1.129` with
`-o IdentitiesOnly=yes -o HostKeyAlias=100.96.39.105 -i /persist/puck/.ssh/puck_household_ed25519`.
The `-L 127.0.0.1:4611:100.96.39.105:4610` bind and the other options are unchanged. The
forward's far end is resolved on the Pi, so it still reaches Slork's tailnet-bound 4610. The
comment and `docs/features.md#slork-chat` now say the tailnet-as-puck route is refused by
policy and the LAN door is the one that works.

- Evaluated `ExecStart` (with `--override-input porch path:/srv/goodfellow/repos/porch-gpui`;
  `flake.lock` unchanged):
  `…/bin/ssh -N -o BatchMode=yes -o IdentitiesOnly=yes -o HostKeyAlias=100.96.39.105 -i /persist/puck/.ssh/puck_household_ed25519 -o ServerAliveInterval=30 -o ServerAliveCountMax=3 -o ExitOnForwardFailure=yes -L 127.0.0.1:4611:100.96.39.105:4610 puck@10.37.1.129`.
  Toplevel drvPath: `/nix/store/ylx9prbgjp0kq8sf8jbj1ix61wyq8mhh-nixos-system-XDDD-26.11.20261122.619c39f.drv`.
- Live check: the same ssh with a spare local port (`-L 127.0.0.1:4699:…:4610`) connected as
  puck, and a TCP connect to 127.0.0.1:4699 succeeded (`forward to 4610 open`).
- Item 2 of "What remains" changes: the rebuild no longer waits on anything. Before the
  switch, as puck: `systemctl --user disable --now puck-slork-tunnel`. Then
  `sudo nixos-rebuild switch --flake .` (after `nix flake update porch` if the lock is still stale).
- Risk, stated once: 10.37.1.129 comes from DHCP. If the Pi's lease moves, the tunnel and the
  LAN door of the alarm wire and succession sync fail until the address is updated or reserved.
  A DHCP reservation on the router would remove that risk.

### micgao's passwordless sudo removed (not by this worker)

`/etc/sudoers.d/010-puck-nopasswd` (micgao `NOPASSWD: ALL`) is gone, done around 13:2x EST.
Verified 13:26:23 EST over the tailnet door: `sudo -n true` as micgao →
`sudo: a password is required`, rc 1. `/etc/sudoers.d/` now holds the Debian defaults plus
`020-puck-relay-reads`. Item 5 of "What remains" is done. Consequence: **the micgao route
still logs in, but no longer reaches root non-interactively.**

### Succession sync rehomed (not by this worker; verified here)

Verified at 13:26 EST:

- Pi: group `succession` (gid 1003) with members `puck,slork`. `puck` is in it
  (`groups=1002(puck),1003(succession)`).
- Mirror `/srv/store/slork/succession.git` (`/var/lib/slork` is a symlink to
  `/srv/store/slork`): `drwxrwsr-x slork:succession`, `core.sharedRepository=1`, HEAD `697e07b`.
- Thread `/var/lib/slork/succession-thread.md`: `-rw-rw-r-- slork:succession`, 188027 bytes,
  13:25.
- `~/bin/succession-sync.sh`: a plain `git push --mirror` and the thread copy, both as
  `puck@10.37.1.129` (key, `HostKeyAlias`), then `puck@100.96.39.105`. No sudo, no micgao.
  Item 4 of "What remains" is done.
- Small gaps in the script, harmless for an idempotent mirror push and plain overwrite, not
  changed: (a) its comment says only ssh exit 255 falls through, but the `if/elif` falls
  through on any push failure (git reports an ssh failure as 128, not 255), so a rejected
  push is retried rather than stopped; (b) the thread copy's `||` likewise falls through on
  any failure; (c) the `git unchanged` branch doesn't exit, so it pushes every run anyway
  (this was already so).

### Where it stands

Every Puck lane that reaches the Pi (tunnel on the branch; alarm wire, succession sync and the
thread copy live) runs as `puck@pi` with the household key. On the Pi it has only the two relay
reads and `succession` group writes. micgao's tailnet login stays by Michael's choice, now
without passwordless sudo. Left for Michael: the XDDD rebuild, which turns on the retargeted
tunnel and retires `puck-slork-tunnel.service`, plus the optional DHCP reservation.

## Addendum — state out of nixcfg (Michael's ruling, 14:0x EST)

Michael reviewed the retargeted tunnel and ruled the problem is state in the
nixcfg repo, period — addresses, ports and key paths are household state, not
config. Commit 122ca4a removes the declared service entirely. The tunnel is
Puck's user unit `puck-slork-tunnel.service` again, reading its state from
`/persist/puck/.config/pi-door/tunnel.env`; running and verified (listening on
127.0.0.1:4611, a request crossed to Slork's App Server and answered 404 from
the far end). The rebuild no longer changes the tunnel; it still brings the
Pi-config mirror, the docs, and micgao's slork-chat client env. The §3 retire
list loses `puck-slork-tunnel.service` — it is the tunnel now, not a relic.
