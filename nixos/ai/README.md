# nixos/ai

Puck is an AI agent that runs on this desktop. XDDD imports four of these modules;
`succession-candidates.nix` belongs to the VPS. More in
[docs/features.md](../../docs/features.md#letta).

**`letta.nix`** runs Puck. `letta-server` is the server, as user `puck` on
`127.0.0.1:4610` with a token; `puck-listener` is a resident terminal session that is
now the fallback cron scheduler. Delete it and Puck stops, and so does every scheduled
turn.

**`puck-door.nix`** wakes Puck on a schedule. A timer ticks every 15 minutes and a
dispatcher decides whether a heartbeat is due; a second timer does the daily letters.
Delete it and Puck still answers but never starts a turn by these timers.

**`puck.nix`** is how people reach Puck: `puck-letta` talks to Puck, `puck-shell` opens a
sandbox with read-only memory, and `slork-letta` talks to Slork on the Pi. Delete it and
those commands go, along with rootless podman, the GPU container specs, and the
system-wide `letta`, `jq` and `bwrap`.

**`puck-services.nix`** is Puck's always-on user services: the aven sync daemon and his
Proton Mail Bridge, declared where the hand-maintained unit files used to be. Delete it
and mail delivery and task sync stop (the hand files stay deleted; see
[docs/features.md](../../docs/features.md#pucks-user-services)).

**`ollama.nix`** runs local models, as a user service started by hand. Delete it and only
local models stop.

**`succession-candidates.nix`** runs the four succession-trial servers on
vps-beauharnois. Delete it and that host no longer evaluates; XDDD does not notice.

Two files are not imported by anything: `puck.nix.simplified` is a draft replacement for
`puck.nix` ([SIMPLIFY-NOTES.md](../../SIMPLIFY-NOTES.md)), and `recorder.sh` is an
orphaned crash recorder.
