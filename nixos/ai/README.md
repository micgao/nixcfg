# nixos/ai

Agent plumbing for the house. Two facts not readable off the modules:

- Everything here is a **system unit**. The `systemd --user` versions died
  silently at the 2026-11-29 seat cutover; a rule from Michael: declared in
  nixcfg, never again.
- The scripts and state these units exec live in each agent's own tree under
  `/persist/letta-household`, not in this repo — which is why the units guard
  with `ConditionPathExists` and skip quietly when a checkout is absent.

What runs: `letta-server-household` (the backend, micgao), the door timers in
`puck-jobs.nix` (heartbeat dispatch, letters), Slork's door in
`slork-door.nix`, the porch profiles from `porch-client.nix`, and the `household-cli`
exposed by `puck.nix`. Everything else is what its file says it is.
