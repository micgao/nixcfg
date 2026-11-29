# nixos/ai

The household agents' modules. XDDD imports seven of these directly from
`nixos/configuration.nix`; `letta.nix` imports two more.

**`letta.nix`** runs Puck: `letta-server` (as `puck`, on the household
backend) and `puck-listener`, the resident TUI that is the fallback cron
scheduler. It also sets `household.appServer.onMicgao = true` and imports
`letta-household.nix` and `slork-door.nix`. Delete it and Puck stops, and so
does every scheduled turn.

**`letta-household.nix`** defines the `household.appServer` options and,
with the flag on, runs `letta-server-household` as `micgao` from
`/persist/letta-household` on port 4610, disabling the old `letta-server` /
`puck-listener` pair. Consumers read url, unit and tokenFile from these
options.

**`puck-door.nix`** wakes Puck on a schedule: a timer every 15 minutes for
heartbeats, a second for the daily letters. The scripts live in puck's home,
not here. Delete it and Puck still answers but never starts a turn by these
timers.

**`puck-client.nix`** declares Puck's agent and conversation ids once, and
generates micgao's porch-chat env file from the household options.

**`puck.nix`** is how people reach Puck: `puck-shell` (a bubblewrap sandbox
over the host store, `~/.letta` read-only), `puck-letta`, `porch-chat`, and
`slork-letta` for Slork on the Pi. It also puts `letta`, `jq` and `bwrap` on
the system path.

**`slork-door.nix`** wires the client for Slork's desktop room: wrappers
around the body in `/srv/goodfellow/slork-door`, and the sops door token.
Its `slork-chat` is `hiPrio` over the one in `slork-chat.nix`.

**`slork-chat.nix`** is the older `slork-chat` wrapper, aimed at Slork's Pi
room through the 4611 tunnel (the tunnel itself is Puck's user unit, not
declared here). Shadowed by `slork-door.nix`; a retirement candidate.

**`musegadget.nix`** turns the desktop into a Muse gadget (see
[docs/musegadget.md](../../docs/musegadget.md)). Dormant until paired.

**`ollama.nix`** runs local models, as a user service started by hand.
Delete it and only local models stop.

**`succession-candidates.nix`** belongs to vps-beauharnois, which imports
it; XDDD does not.

**`nono/crew-worker.json`** is the sandbox profile for crew workers, not a
Nix module.
