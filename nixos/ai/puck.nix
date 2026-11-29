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

    # Michael's chat client. It lost its system-path provider when
    # slork-chat.nix was retired (d942dc2) — that module installed the raw
    # porch client as a side effect. The client reads the runner's
    # ~/.config/puck-chat/env (declared in puck-client.nix homeLinks for
    # micgao), so the raw package is all that is needed.
    inputs.porch.packages.${pkgs.stdenv.hostPlatform.system}.porch-chat
  ];
}
