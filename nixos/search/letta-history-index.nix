# Manual QMD history refresh: no timer, no service. `qmd-history-refresh`
# exports Letta transcripts to per-day Markdown under
# /persist/letta-household/.letta/search/history/ and re-indexes them; without
# a run the `history` collection stays at the days it last saw.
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
