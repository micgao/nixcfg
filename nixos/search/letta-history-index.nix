{
  inputs,
  pkgs,
  ...
}:
let
  qmd = inputs.llm-agents.packages.${pkgs.stdenv.hostPlatform.system}.qmd;
in
{
  environment.systemPackages = [
    qmd
    pkgs.qmd-history-refresh
  ];
}
