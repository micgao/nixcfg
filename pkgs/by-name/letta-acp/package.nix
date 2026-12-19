{
  lib,
  pkgs,
  buildNpmPackage,
  fetchurl,
  importNpmLock,
  nodejs_22,
  python3,
  gnumake,
  gcc,
}:
let
  # Full nodejs, not slim: node-gyp needs the Python that comes with it.
  nodejs = nodejs_22;

  # The registry tarball ships no lockfile. This one was generated from its
  # package.json (`npm install --package-lock-only`); regenerate on a bump.
  packageLock = lib.importJSON ./package-lock.json;
in
buildNpmPackage (finalAttrs: {
  pname = "letta-acp";
  version = "0.1.11";

  src = fetchurl {
    url = "https://registry.npmjs.org/@letta-ai/letta-acp/-/letta-acp-${finalAttrs.version}.tgz";
    hash = "sha256-h0NuX9S8eBwPYOLC/Pjtpcizwkv6GMd6kcPVqXzR1Yc=";
  };

  inherit nodejs;

  # importNpmLock fetches each dependency by its lockfile integrity and its
  # hook puts the lockfile in place, so the source needs no patching.
  npmDeps = importNpmLock {
    package = packageLock.packages."";
    inherit packageLock;
  };
  # The hook's nodejs supplies node-gyp's headers; build against the runtime.
  npmConfigHook = importNpmLock.npmConfigHook.override {
    callPackages = lib.callPackagesWith (pkgs // { inherit nodejs; });
  };

  # node-pty (via @letta-ai/letta-code) compiles a native addon with node-gyp.
  nativeBuildInputs = [
    python3
    gnumake
    gcc
  ];

  # dist/ ships prebuilt. npm pack runs `prepare` (tsc, with no tsconfig in
  # the tarball) even under --ignore-scripts, so the patch drops it.
  dontNpmBuild = true;
  patches = [ ./drop-prepare.patch ];

  meta = {
    description = "ACP adapter that exposes a Letta agent to ACP clients";
    homepage = "https://github.com/letta-ai/letta-acp";
    license = lib.licenses.asl20;
    mainProgram = "letta-acp";
  };
})
