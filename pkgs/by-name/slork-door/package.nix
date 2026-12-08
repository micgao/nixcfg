# See docs/glue-law.md
{
  lib,
  writers,
  symlinkJoin,
  nodejs,
}:
let
  # --set-default, not --set: baked defaults the caller's environment
  # can still override — which is what the tests use to point the door
  # at a fake token and body. SLORK_DOOR_NAME below stays --set: it is
  # the binary's identity, not configuration.
  config = [
    "--set-default"
    "SLORK_DOOR_AGENT"
    "agent-local-cb8ef97c-5104-4df5-a9cf-f3803d248c0d"
    "--set-default"
    "SLORK_DOOR_TOKEN_FILE"
    "/run/secrets/slork-door/token"
    "--set-default"
    "SLORK_DOOR_URL"
    "ws://127.0.0.1:4610"
    "--prefix"
    "PATH"
    ":"
    (lib.makeBinPath [ nodejs ])
  ];
  # The name is baked in per binary: dispatch on argv[0] does not
  # survive makeWrapper, whose binaries all exec the same
  # .slork-door-wrapped script — before this, every name ran the
  # slork-talk body.
  mk =
    name:
    writers.writePython3Bin name
      {
        makeWrapperArgs = config ++ [
          "--set"
          "SLORK_DOOR_NAME"
          name
        ];
      }
      ./slork-door.py;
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
