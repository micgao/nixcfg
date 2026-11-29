# See docs/glue-law.md
{
  lib,
  writers,
  rustic,
}:
let
  backup = writers.writePython3Bin "rustic-backup" {
    makeWrapperArgs = [
      "--prefix"
      "PATH"
      ":"
      (lib.makeBinPath [ rustic ])
    ];
  } ./rustic-backup.py;
  tests = writers.writePython3Bin "rustic-backup-tests" {
    makeWrapperArgs = [
      "--set"
      "RUSTIC_BACKUP"
      (lib.getExe backup)
    ];
  } ./test_rustic-backup.py;
in
backup.overrideAttrs { passthru.tests = tests; }
