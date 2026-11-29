# See docs/glue-law.md
{ lib, writers }:
let
  token = writers.writePython3Bin "letta-token" { } ./letta-token.py;
  tests = writers.writePython3Bin "letta-token-tests" {
    makeWrapperArgs = [
      "--set"
      "LETTA_TOKEN"
      (lib.getExe token)
    ];
  } ./test_letta-token.py;
in
token.overrideAttrs { passthru.tests = tests; }
