# See docs/glue-law.md
{
  lib,
  writers,
  stdenv,
  python3,
  inputs,
  letta-patched,
}:
let
  qmd = inputs.llm-agents.packages.${stdenv.hostPlatform.system}.qmd;
  refresh = writers.writePython3Bin "qmd-history-refresh" {
    makeWrapperArgs = [
      "--suffix"
      "PATH"
      ":"
      (lib.makeBinPath [
        python3
        letta-patched
        qmd
      ])
      "--set-default"
      "QMD_HISTORY_EXPORT"
      (toString ./letta-history-export.py)
      "--set-default"
      "QMD_HISTORY_SOURCES"
      (toString ./history-sources.json)
    ];
  } ./qmd-history-refresh.py;
  tests = writers.writePython3Bin "qmd-history-refresh-tests" {
    makeWrapperArgs = [
      "--set"
      "QMD_HISTORY_REFRESH"
      (lib.getExe refresh)
    ];
  } ./test_qmd-history-refresh.py;
in
refresh.overrideAttrs { passthru.tests = tests; }
