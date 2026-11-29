# Puck's entry points. Puck himself runs in nixos/ai/letta.nix; this
# file only provides ways in. The wrappers (household-letta, porch-chat)
# are pkgs.puck-wrappers; see docs/glue-law.md.
{ pkgs, ... }:
{
  environment.systemPackages = [
    pkgs.puck-wrappers

    # On the system path so `letta` resolves for the services and door units.
    pkgs.letta-patched

    # Tools puck's own scripts exec by bare name must be here, not in a
    # user profile.
    pkgs.jq
  ];
}
