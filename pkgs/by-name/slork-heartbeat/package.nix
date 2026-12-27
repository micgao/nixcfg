# See docs/glue-law.md
{
  lib,
  writers,
  slork-door,
}:
let
  heartbeat = writers.writePython3Bin "slork-heartbeat" {
    makeWrapperArgs = [
      "--suffix"
      "PATH"
      ":"
      (lib.makeBinPath [ slork-door ])
    ];
  } ./slork-heartbeat.py;
  tests = writers.writePython3Bin "slork-heartbeat-tests" {
    makeWrapperArgs = [
      "--set"
      "SLORK_HEARTBEAT_BIN"
      (lib.getExe heartbeat)
    ];
  } ./test_slork-heartbeat.py;
in
heartbeat.overrideAttrs { passthru.tests = tests; }
