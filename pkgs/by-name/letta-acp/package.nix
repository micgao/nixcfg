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

  # The household's fork of Cameron Pfiffer's languid ACP adapter, on a Letta
  # backend (see its README): it replaces @letta-ai/letta-acp 0.1.11, whose
  # prompts hung while background runs (reflection, dreams) were active.
  # The repo is outside this flake; it comes in as a pinned flake input
  # (see flake.nix) so restricted CI evaluation can fetch it. The overlay
  # already passes inputs into every package's scope.
  src = inputs.clappercp;
in
buildNpmPackage {
  pname = "letta-acp";
  version = (lib.importJSON "${src}/package.json").version;
  inherit src nodejs;

  # importNpmLock reads the repo's package.json and package-lock.json and
  # fetches each dependency by its lockfile integrity.
  npmDeps = importNpmLock { npmRoot = src; };
  npmConfigHook = importNpmLock.npmConfigHook.override {
    callPackages = lib.callPackagesWith (pkgs // { inherit nodejs; });
  };

  # The Letta SDK names @letta-ai/letta-code as a peer, but the adapter only
  # uses its remote client: the peer (and its native node-pty) stays out, so
  # nothing compiles. The repo's .npmrc says the same; this covers every npm
  # step here, prune included.
  npmFlags = [ "--legacy-peer-deps" ];

  # npmBuildHook runs `npm run build`: tsc compiles src/ to dist/.

  meta = {
    description = "ACP adapter that exposes a Letta agent to ACP clients (household fork of languid's)";
    license = lib.licenses.mit;
    mainProgram = "letta-acp";
  };
}
