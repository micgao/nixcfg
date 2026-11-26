# See docs/features.md#one-way-glass and docs/glue-law.md
{
  lib,
  writers,
  acl,
}:
let
  path = [
    "--prefix"
    "PATH"
    ":"
    (lib.makeBinPath [ acl ])
  ];
  glass = writers.writePython3Bin "one-way-glass" { makeWrapperArgs = path; } ./one-way-glass.py;
  # Not a sandbox check: it needs the puck and micgao users. Run as puck:
  # nix run .#one-way-glass.tests
  tests = writers.writePython3Bin "one-way-glass-tests" {
    makeWrapperArgs = path ++ [
      "--set"
      "ONE_WAY_GLASS"
      (lib.getExe glass)
    ];
  } ./test_one_way_glass.py;
in
glass.overrideAttrs { passthru.tests = tests; }
