# Puck's entry points. Puck himself runs in nixos/ai/letta.nix; this
# file only provides ways in. household-letta (the CLI against the
# household state) is pkgs.household-cli; see docs/glue-law.md.
{
  pkgs,
  inputs,
  ...
}:
{
  environment.systemPackages = [
    pkgs.household-cli

    # On the system path so `letta` resolves for the services and door units.
    pkgs.letta-patched

    # Tools puck's own scripts exec by bare name must be here, not in a
    # user profile.
    pkgs.jq

    # Michael's chat client: the raw stoop-chat package, no wrapper.
    # It reads the runner's profiles in ~/.config/stoop (declared in
    # stoop-client.nix homeLinks for micgao) and selects a resident
    # with --profile.
    inputs.stoop.packages.${pkgs.stdenv.hostPlatform.system}.stoop-chat
  ];
}
