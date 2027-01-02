{
  lib,
  pkgs,
  buildNpmPackage,
  importNpmLock,
  nodejs_22,
  inputs,
}:
let
  nodejs = nodejs_22;

  src = inputs.clappercp;
in
buildNpmPackage {
  pname = "letta-acp";
  version = (lib.importJSON "${src}/package.json").version;
  inherit src nodejs;

  npmDeps = importNpmLock { npmRoot = src; };
  npmConfigHook = importNpmLock.npmConfigHook.override {
    callPackages = lib.callPackagesWith (pkgs // { inherit nodejs; });
  };

  npmFlags = [ "--legacy-peer-deps" ];

  meta = {
    description = "ACP adapter that exposes a Letta agent to ACP clients (household fork of languid's)";
    license = lib.licenses.mit;
    mainProgram = "letta-acp";
  };
}
