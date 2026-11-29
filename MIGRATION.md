# Household App Server: puck → micgao's seat

Status: **prepared, not applied.** The module is `nixos/ai/letta-household.nix`, imported
from `letta.nix`, behind `household.appServer.onMicgao` (default `false`). With the flag
off, the system derivation is byte-identical to before. I checked that on 2026-11-28: the
same toplevel `.drv` with and without the change.

## What moves, what doesn't

| | Before | After |
|---|---|---|
| Unit | `letta-server` (User=puck) + `puck-listener` | `letta-server-household` (User=micgao); both old units masked |
| Listen | `ws://127.0.0.1:4610` | **same**, so nothing has to re-learn a URL |
| State (`$HOME/.letta`) | `/persist/puck/.letta` | `/persist/letta-household/.letta` (0700 micgao:users) |
| Token | `/persist/puck/.config/letta-app-server/token` (puck, 0600) | sops `letta-household/token` → `/run/secrets/letta-household/token` (micgao:goodfellow 0440), **same value** |

The URL and the token value stay the same. That makes the cutover a change of owner and
paths only: any client that still holds the old token keeps working.

## Decision: where the data goes

- **`/home/micgao/.letta` (rejected).** That is Juniper's live backend, served by
  `letta-server-micgao` on 4613. A second server on the same `~/.letta` would share
  `settings.json`, the `lc-local-backend` store and the root cron lease with it. Merging
  two backends is not "simple".
- **Leave it at `/persist/puck/.letta` and give micgao write access (rejected).** It would
  be a micgao-run server writing into puck's home, with ACLs to keep in sync. It also keeps
  the state in the directory `puck-shell` ro-binds and the token directory sits beside it,
  and leaves the question of who owns the files open.
- **Chosen: `/persist/letta-household`, set as the unit's `HOME`.** It is a separate root,
  so it gets its own `~/.letta`, cron lease and settings, and it cannot collide with
  Juniper. `/persist` is never wiped, so it needs no `persist` entry. It is a **copy**:
  `/persist/puck/.letta` stays untouched as the rollback image.
  - Cost: state now lives in two places, and the puck copy goes stale from cutover on.
    `puck-shell`'s read-only view of `~/.letta` and `puck-letta` both keep showing the
    frozen copy (see Follow-ups).
  - Cost: `$HOME` is overridden, but ssh reads `~/.ssh` from passwd. Puck's turns would
    see **micgao's** ssh keys, not `/persist/puck/.ssh`.

## Plainly: what running as micgao means

Puck's tool calls (Bash, file edits) and Slork's (blanket-allow `canUseTool` since
2026-11-28) will execute **as micgao**: a wheel user, with all of `/home/micgao`, Juniper's
backend, micgao's ssh keys and the `sops` secrets micgao owns. Today they run as puck,
which has none of that. That is the point of "micgao's seat", but it is a real widening of
privilege. Decide it on purpose. A dedicated system user (as on vps-beauharnois's
`letta-local`) would avoid it if that is preferred.

## The restart caveat

**Cutover stops the running server.** Every live session on 4610 drops, Puck's own
included, along with Slork's room, any porch-chat attachment, the relay and any
heartbeat or letters turn in flight. `nixos-rebuild switch` would do this anyway,
because it stops the masked `letta-server`. So cutover happens:

1. **after Slork's succession trial has completed**, never during it, and
2. **at idle**: no turn running and no timer about to fire
   (`systemctl list-timers 'puck-*'`; the heartbeat ticks every 15 min, letters at 09:17).

Rollback is a restart too.

## Consumers

| Consumer | How it finds the server | Change at cutover |
|---|---|---|
| puck-door (`puck-heartbeat`, `puck-letters`, User=puck) | `nixos/ai/puck-door.nix` → `household.appServer.{url,unit,tokenFile}` | Automatic with the flag: `Requisite=`/`After=` move to `letta-server-household`, `PUCK_TOKEN_FILE` moves to the sops path (puck reads it via group `goodfellow`) |
| porch, micgao (`~micgao/.config/puck-chat/env`, from `puck-client.nix`) | `PUCK_APP_URL`, `PUCK_TOKEN_FILE` | **Manual patch needed**: `puck-client.nix` is micgao-owned 0644 and I could not edit it. Apply the patch below. |
| porch, puck (`porch-chat` wrapper in `puck.nix` → `~puck/.config/puck-chat/env`, hand-written) | same keys | Keeps working, because the old token file still exists and has the same value. Re-point `PUCK_TOKEN_FILE` to `/run/secrets/letta-household/token` before the old token is ever removed. |
| Slork's door (`slork-door`, `slork-talk`, `slork-chat`: `nixos/ai/slork-door.nix`, **untracked**) | `household.slork.url` (4610), `tokenFile` = sops `slork-door/token`, a *copy* of the 4610 token | None at cutover: same port, same value. Follow-up: set `tokenFile` to `config.household.appServer.tokenFile` and drop the copy. Note that `slork-door.nix` and `secrets/slork-door.yaml` are untracked, so the flake does not see them until they are `git add`ed. |
| `/srv/goodfellow/slork-door/*.mjs` token copies | `SLORK_TOKEN(_FILE)` from the wrappers; their built-in defaults name puck's path | None while the value is unchanged. Any caller that runs the scripts *without* the wrapper still reads puck's old file. Grep for it before you delete that file. |
| Pi relay (`wsUrl ws://127.0.0.1:4611`, via ssh tunnel) | The tunnel's far end is desktop `127.0.0.1:4610`. Its auth is whatever token copy the relay holds, or `slork-talk` over tailnet ssh (sops token) | **Nothing**: the tunnel lands on the same port, and the token value is unchanged. The ssh login user of the tunnel is unrelated to the server's user. Only a token rotation would need the relay's copy updated. I could not see the Pi config from here, so check on the Pi where its token comes from before you rotate. |

### puck-client.nix patch (for micgao to apply)

```diff
-  # Must match the port pinned in letta.nix. No /ws suffix: that is the
-  # door's PUCK_URL, a different consumer of the same server.
-  appServerUrl = "ws://127.0.0.1:4610";
-
-  # The token path is letta.nix's appServerTokenFile, ...
-  puckChatEnv = pkgs.writeText "puck-chat-env" ''
-    PUCK_APP_URL=${appServerUrl}
-    PUCK_TOKEN_FILE=${puckHome}/.config/letta-app-server/token
+  # From letta-household.nix. No /ws suffix: that is the door's PUCK_URL.
+  appServer = config.household.appServer;
+
+  puckChatEnv = pkgs.writeText "puck-chat-env" ''
+    PUCK_APP_URL=${appServer.url}
+    PUCK_TOKEN_FILE=${appServer.tokenFile}
```

With the flag off, this evaluates to the same file as today, so it can land before cutover.
`puckHome` then becomes unused and can be dropped.

## Cutover

**Prep (any time, no live effect):**

1. Create the secret with the **current** token value. Then `git add` it, because the
   flake ignores untracked files:
   ```sh
   sudo cat /persist/puck/.config/letta-app-server/token   # copy the value
   sops secrets/letta-household.yaml                       # letta-household:\n  token: <value>
   git add secrets/letta-household.yaml
   ```
2. Apply the `puck-client.nix` patch above.
3. In `nixos/ai/letta.nix`, under the `imports` line, add
   `household.appServer.onMicgao = true;` but do **not** commit or switch yet. Build it:
   `nix build .#nixosConfigurations.XDDD.config.system.build.toplevel`.

**At idle, after the succession trial:**

4. Stop the old server and anything that would write to it (this is the restart):
   ```sh
   sudo systemctl stop puck-heartbeat.timer puck-letters.timer puck-listener letta-server
   ```
5. Copy the state (copy, not move), owned by micgao, without puck's ACLs:
   ```sh
   sudo install -d -m 0700 -o micgao -g users /persist/letta-household
   sudo rsync -aHS --numeric-ids --chown=micgao:users /persist/puck/.letta/ /persist/letta-household/.letta/
   sudo setfacl -R -b /persist/letta-household
   sudo rsync -aHSn --delete -i /persist/puck/.letta/ /persist/letta-household/.letta/   # expect only owner/perm noise
   sudo grep -rlI /persist/puck /persist/letta-household/.letta --include='*.json' | head
   ```
   Look at any hit in the last command. `settings.json` and `crons.json` may name puck's home.
   Paths to `/persist/puck/puck-door` are fine, because the door stays there and runs as
   puck. Paths into `/persist/puck/.letta` must be rewritten to `/persist/letta-household/.letta`.
6. `sudo nixos-rebuild switch --flake .`
7. Check:
   ```sh
   systemctl status letta-server-household            # active, User=micgao
   systemctl is-enabled letta-server puck-listener    # masked
   sudo ss -ltnp | grep 4610                          # one listener, the micgao node
   sudo systemctl start puck-heartbeat.service; journalctl -u puck-heartbeat -n 30
   slork-door --agent                                 # Slork's room answers
   porch-chat                                         # Puck answers on local-conv-361
   ```
   Then send one message through the Pi relay. Once it is all green, commit the flag, the
   secret and the patch.

## Rollback

The old state at `/persist/puck/.letta` and the old token file are untouched, so rollback
is a flag flip:

1. Stop the new server: `sudo systemctl stop letta-server-household`.
2. If anything since cutover should survive, copy it back first:
   `sudo rsync -aHS --chown=puck:puck /persist/letta-household/.letta/ /persist/puck/.letta/`.
   Otherwise everything written since cutover is lost from Puck's and Slork's view.
3. Set `onMicgao = false` (or `sudo nixos-rebuild switch --rollback`) and switch.
   `letta-server` and `puck-listener` come back on puck's state, and the door re-points.
   No client config changes: the token value never changed.

Rollback is also a restart, so do it at idle.

## Follow-ups after a settled cutover

- Point `household.slork.tokenFile` at `config.household.appServer.tokenFile` and retire
  the `slork-door/token` copy.
- Re-point `~puck/.config/puck-chat/env` and grep `/srv/goodfellow/slork-door` for the old
  token path. Then delete `/persist/puck/.config/letta-app-server/token` and **rotate**:
  edit the sops value and restart the server at idle. Every copy must follow, the relay's
  included.
- `puck.nix`: `puck-letta` and `puck-shell` still look at `/persist/puck/.letta`. Re-target
  them or remove them, so no one runs a CLI against the frozen copy.
- Once the rollback window is closed, delete `letta-server`, `puck-listener`, the old token
  script and the flag, and archive `/persist/puck/.letta`.
- The fallback cron TUI (`puck-listener`) is retired, not moved. letta-server holds the
  lease since 0.34.70, so this should not matter. Watch the first heartbeat cycle.
