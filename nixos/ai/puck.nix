# Puck's entry points. Puck himself runs in letta-household.nix; this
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

    # Michael's chat clients: the raw stoop packages, no wrappers.
    # They read the runner's profiles in ~/.config/stoop (declared in
    # stoop-client.nix homeLinks for micgao) and select a resident
    # with --profile. stoop-chat is the terminal client (break-glass);
    # stoop-gpui is the GPUI window over the same worker core.
    inputs.stoop.packages.${pkgs.stdenv.hostPlatform.system}.stoop-chat
    inputs.stoop.packages.${pkgs.stdenv.hostPlatform.system}.stoop-gpui
  ];
}
