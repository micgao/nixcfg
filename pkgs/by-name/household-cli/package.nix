# See docs/glue-law.md
{
  lib,
  writers,
  letta-patched,
}:
let
  config = [
    # --set-default: baked defaults, still overridable from the environment —
    # which is what the tests need to intercept the exec.
    "--set-default"
    "HOUSEHOLD_CLI_LETTA"
    (lib.getExe letta-patched)
    # The live household backend state root (the CLI reads its state under
    # $HOME/.letta). No re-exec: the state is micgao-owned 0700.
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
