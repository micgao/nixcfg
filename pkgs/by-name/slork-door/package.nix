{
  lib,
  writers,
  symlinkJoin,
  nodejs,
}:
let
  config = [
    "--set-default"
    "SLORK_DOOR_AGENT"
    "agent-local-cb8ef97c-5104-4df5-a9cf-f3803d248c0d"
    "--set-default"
    "SLORK_DOOR_TOKEN_FILE"
    "/run/secrets/slork-door/token"
    "--prefix"
    "PATH"
    ":"
    (lib.makeBinPath [ nodejs ])
  ];
  mk =
    name:
    writers.writePython3Bin name {
      makeWrapperArgs = config ++ [
        "--set"
        "SLORK_DOOR_NAME"
        name
      ];
    } ./slork-door.py;
  pkg = symlinkJoin {
    name = "slork-door";
    paths = [
      (mk "slork-door")
      (mk "slork-talk")
    ];
  };
  tests = writers.writePython3Bin "slork-door-tests" {
    makeWrapperArgs = [
      "--set"
      "SLORK_DOOR_BIN"
      "${pkg}/bin"
    ];
  } ./test_slork-door.py;
in
pkg.overrideAttrs { passthru.tests = tests; }
