# See docs/glue-law.md
{ lib, writers }:
let
  prepare = writers.writePython3Bin "succession-prepare" { }
    ./succession-prepare.py;
  tests = writers.writePython3Bin "succession-prepare-tests" {
    makeWrapperArgs = [
      "--set"
      "SUCCESSION_PREPARE"
      (lib.getExe prepare)
    ];
  } ./test_succession-prepare.py;
in
prepare.overrideAttrs { passthru.tests = tests; }
