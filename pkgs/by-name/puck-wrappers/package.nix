# See docs/glue-law.md
{
  lib,
  writers,
  symlinkJoin,
  buildEnv,
  bashInteractive,
  coreutils,
  git,
  ripgrep,
  nodejs,
  curl,
  cacert,
  bubblewrap,
  letta-patched,
  openssh,
  inputs,
  stdenv,
}:
let
  # PATH inside the puck-shell sandbox: the basic tools she uses,
  # instead of whatever micgao's session happens to carry.
  sandboxTools = buildEnv {
    name = "puck-shell-tools";
    paths = [
      coreutils
      bashInteractive
      git
      openssh
      nodejs
      ripgrep
      curl
      cacert
    ];
  };
  porchChat =
    inputs.porch.packages.${stdenv.hostPlatform.system}.porch-chat;
  config = [
    "--set"
    "PUCK_WRAPPERS_HOME"
    "/persist/puck"
    "--set"
    "PUCK_WRAPPERS_BWRAP"
    (lib.getExe bubblewrap)
    "--set"
    "PUCK_WRAPPERS_LETTA"
    (lib.getExe letta-patched)
    "--set"
    "PUCK_WRAPPERS_PORCH"
    (lib.getExe porchChat)
    "--set"
    "PUCK_WRAPPERS_SSH"
    "${openssh}/bin/ssh"
    "--set"
    "PUCK_WRAPPERS_SANDBOX_PATH"
    "${sandboxTools}/bin"
    "--set"
    "PUCK_WRAPPERS_CACERT"
    "${cacert}/etc/ssl/certs/ca-bundle.crt"
    "--set"
    "PUCK_WRAPPERS_SLORK_AGENT"
    "agent-local-909e6e5d-bcf1-4d2e-ba83-b5ff5666f731"
    "--set"
    "PUCK_WRAPPERS_BASH"
    "${bashInteractive}/bin/bash"
  ];
  mk =
    name:
    writers.writePython3Bin name { makeWrapperArgs = config; }
      ./puck-wrappers.py;
  pkg = symlinkJoin {
    name = "puck-wrappers";
    paths = [
      (mk "puck-shell")
      (mk "puck-letta")
      (mk "porch-chat")
      (mk "slork-letta")
    ];
  };
  tests = writers.writePython3Bin "puck-wrappers-tests" {
    makeWrapperArgs = [
      "--set"
      "PUCK_WRAPPERS_BIN"
      "${pkg}/bin"
      "--set"
      "PUCK_WRAPPERS_PY"
      "${./puck-wrappers.py}"
    ];
  } ./test_puck-wrappers.py;
in
pkg.overrideAttrs { passthru.tests = tests; }
