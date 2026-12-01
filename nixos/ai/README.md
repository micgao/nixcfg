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

**`puck-timers.nix`** runs Puck's background jobs as system units: the
hourly rounds (the household sweep that also catches new mail), the serving
probe, the weekly self-audit and the hourly succession mirror push. They were
`systemd --user` units of `puck` and died silently at the 2026-11-29 seat
cutover, when puck lost its session; system units survive any uid or session
change. They run as `micgao` because only micgao can enter the live tree
(`/persist/letta-household`, 0700). The scripts live in its `puck/`
directory, not here.

**`puck-client.nix`** declares Puck's agent and conversation ids once, and
generates micgao's porch-chat env file from the household options.

**`puck.nix`** is how people reach Puck: it installs `pkgs.household-cli`
(`household-letta`, the letta CLI against the household state at
`/persist/letta-household`). `porch-chat` is the raw porch client, reached
through micgao's env file from `puck-client.nix`. It also puts
`letta` and `jq` on the system path.

**`slork-door.nix`** wires the client for Slork's desktop room: it
installs `pkgs.slork-door` (wrappers around the body in
`/srv/goodfellow/slork-door`) and declares the sops door token.

**`musegadget.nix`** turns the desktop into a Muse gadget (see
[docs/musegadget.md](../../docs/musegadget.md)). Dormant until paired.

**`ollama.nix`** runs local models, as a user service started by hand.
Delete it and only local models stop.

**`succession-candidates.nix`** belongs to vps-beauharnois, which imports
it; XDDD does not.

**`nono/crew-worker.json`** is the sandbox profile for crew workers, not a
Nix module.
