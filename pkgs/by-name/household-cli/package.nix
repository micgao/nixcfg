{
  lib,
  writers,
  letta-patched,
}:
let
  config = [
    "--set-default"
    "HOUSEHOLD_CLI_LETTA"
    (lib.getExe letta-patched)
    "--set-default"
    "HOUSEHOLD_CLI_HOME"
    "/persist/letta-household"
  ];
in
(writers.writePython3Bin "household-letta" { makeWrapperArgs = config; } ./household-letta.py)
.overrideAttrs
  {
    passthru.tests = writers.writePython3Bin "household-cli-tests" {
      makeWrapperArgs = [
        "--set"
        "HOUSEHOLD_CLI_SRC"
        "${./household-letta.py}"
      ];
    } ./test_household-cli.py;
  }
