{
  lib,
  pkgs,
  buildNpmPackage,
  importNpmLock,
  nodejs_22,
}:
let
  nodejs = nodejs_22;

  # The household's fork of Cameron Pfiffer's languid ACP adapter, on a Letta
  # backend (see its README): it replaces @letta-ai/letta-acp 0.1.11, whose
  # prompts hung while background runs (reflection, dreams) were active.
  # The repo is outside this flake, and pure evaluation refuses its absolute
  # path, so a pinned commit of it is fetched by git. To take new work, set
  # rev to `git -C /srv/goodfellow/repos/letta-acp rev-parse HEAD`.
  rev = "548c0a0ef0ff013782fceb21558da1de734f6d0d";
  src = builtins.fetchGit {
    url = "https://github.com/micgao/clappercp.git";
    ref = "main";
    inherit rev;
  };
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
