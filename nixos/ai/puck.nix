{
  pkgs,
  inputs,
  ...
}:
{
  environment.systemPackages = [
    pkgs.household-cli

    pkgs.letta-patched

    pkgs.jq

    inputs.stoop.packages.${pkgs.stdenv.hostPlatform.system}.stoop-chat
    inputs.stoop.packages.${pkgs.stdenv.hostPlatform.system}.stoop-gpui
  ];
}
