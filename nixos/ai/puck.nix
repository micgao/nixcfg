# Puck's entry points. Puck himself runs in nixos/ai/letta.nix; this
# file only provides ways in. The wrappers (puck-shell, puck-letta,
# porch-chat, slork-letta) are pkgs.puck-wrappers, including the
# bubblewrap sandbox puck-shell runs; see docs/glue-law.md.
{ pkgs, ... }:
{
  environment.systemPackages = [
    pkgs.puck-wrappers

    # On the system path so `letta` resolves for puck and the services.
    # Absent from the sandbox on purpose: no second server against the
    # same state.
    pkgs.letta-patched

    # Tools puck's own scripts exec by bare name must be here, not in a
    # user profile.
    pkgs.jq

    # Present for general use; does NOT fix letta's /bin/true sandbox
    # probe. puck-wrappers carries its own bwrap path.
    pkgs.bubblewrap
  ];
}
