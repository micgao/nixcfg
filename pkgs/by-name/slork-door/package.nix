# See docs/glue-law.md
{
  lib,
  writers,
  symlinkJoin,
  nodejs,
  inputs,
  stdenv,
}:
let
  porchChat =
    inputs.porch.packages.${stdenv.hostPlatform.system}.porch-chat-static;
  config = [
    "--set"
    "SLORK_DOOR_AGENT"
    "agent-local-cb8ef97c-5104-4df5-a9cf-f3803d248c0d"
    "--set"
    "SLORK_DOOR_TOKEN_FILE"
    "/run/secrets/slork-door/token"
    "--set"
    "SLORK_DOOR_URL"
    "ws://127.0.0.1:4610"
    "--set"
    "SLORK_DOOR_PORCH_CHAT"
    "${porchChat}/bin/porch-chat"
    "--prefix"
    "PATH"
    ":"
    (lib.makeBinPath [ nodejs ])
  ];
  mk =
    name:
    writers.writePython3Bin name { makeWrapperArgs = config; }
      ./slork-door.py;
  pkg = symlinkJoin {
    name = "slork-door";
    paths = [
      (mk "slork-door")
      (mk "slork-talk")
      (mk "slork-chat")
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
