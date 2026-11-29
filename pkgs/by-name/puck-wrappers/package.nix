# See docs/glue-law.md
{
  lib,
  writers,
  symlinkJoin,
  letta-patched,
  inputs,
  stdenv,
}:
let
  porchChat =
    inputs.porch.packages.${stdenv.hostPlatform.system}.porch-chat;
  config = [
    # --set-default: baked defaults, still overridable from the environment —
    # which is what the tests need to intercept the execs.
    # porch-chat re-execs as puck and chdirs to her home.
    "--set-default"
    "PUCK_WRAPPERS_HOME"
    "/persist/puck"
    "--set-default"
    "PUCK_WRAPPERS_LETTA"
    (lib.getExe letta-patched)
    "--set-default"
    "PUCK_WRAPPERS_PORCH"
    (lib.getExe porchChat)
    # household-letta: the live household backend state root (the CLI reads
    # its state under $HOME/.letta). No re-exec: the state is micgao 0700.
    "--set-default"
    "PUCK_WRAPPERS_HOUSEHOLD_HOME"
    "/persist/letta-household"
  ];
  mk =
    name:
    writers.writePython3Bin name { makeWrapperArgs = config; }
      ./puck-wrappers.py;
  pkg = symlinkJoin {
    name = "puck-wrappers";
    paths = [
      (mk "household-letta")
      (mk "porch-chat")
    ];
  };
  tests = writers.writePython3Bin "puck-wrappers-tests" {
    makeWrapperArgs = [
      "--set"
      "PUCK_WRAPPERS_BIN"
      "${pkg}/bin"
      "--set"
      "PUCK_WRAPPERS_PY"
      "${./puck-wrappers.py}"
    ];
  } ./test_puck-wrappers.py;
in
pkg.overrideAttrs { passthru.tests = tests; }
