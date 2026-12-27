# See docs/glue-law.md
{
  lib,
  writers,
  systemd,
  coreutils,
}:
let
  capture = writers.writePython3Bin "gpu-wedge-capture" {
    makeWrapperArgs = [
      "--suffix"
      "PATH"
      ":"
      (lib.makeBinPath [
        systemd
        coreutils
      ])
    ];
  } ./gpu-wedge-capture.py;
  tests = writers.writePython3Bin "gpu-wedge-capture-tests" {
    makeWrapperArgs = [
      "--set"
      "GPU_WEDGE_CAPTURE_BIN"
      (lib.getExe capture)
    ];
  } ./test_gpu-wedge-capture.py;
in
capture.overrideAttrs { passthru.tests = tests; }
