{
  lib,
  stdenvNoCC,
  fetchurl,
  fetchPnpmDeps,
  pnpmConfigHook,
  pnpm_10,
  nodejs_24,
  python3,
  buildPackages,
}:
let
  nodejs = nodejs_24;
  pnpm = pnpm_10;

  # The stable client release published in upstream's client-release.json.
  version = "1.38.0";
  revision = "95a810cd0131e19be7b7ef82ce2eafb62886781f";
  sourceHash = "143033b2f20fd477f81cc6b09376364c9d23d30023b0fa8d3eca8566134f9e42";
in
stdenvNoCC.mkDerivation (finalAttrs: {
  pname = "languid";
  inherit version;

  src = fetchurl {
    url = "https://tangled.org/cameron.stream/languid/archive/${revision}.tar.gz";
    hash = "sha256-FDAzsvIP1Hf4HMawk3Y2TJ0j0wAjsPqNPsqFZhNPnkI=";
  };

  nativeBuildInputs = [
    nodejs
    pnpm
    pnpmConfigHook
  ];

  pnpmDeps = fetchPnpmDeps {
    inherit (finalAttrs) pname version src;
    inherit pnpm;
    fetcherVersion = 5;
    hash = "sha256-/uUU6su3j2OFRxM5/KBvbUPPVK5O+N5W6kMlWZNyewc=";
  };

  dontBuild = true;
  installPhase = "${lib.getExe buildPackages.python3} ${./install.py} ${./launch.py}";
  doInstallCheck = stdenvNoCC.buildPlatform.canExecute stdenvNoCC.hostPlatform;
  installCheckPhase = "${lib.getExe buildPackages.python3} ${./install.py} --check";

  env = {
    LANGUID_NODE = lib.getExe nodejs;
    LANGUID_PYTHON = lib.getExe python3;
    LANGUID_PACKAGE_VERSION = finalAttrs.version;
    LANGUID_PACKAGE_REVISION = revision;
    LANGUID_PACKAGE_SHA256 = sourceHash;
  };

  meta = {
    description = "Terminal client for Languid agents";
    homepage = "https://languid.ai";
    license = lib.licenses.mit;
    mainProgram = "languid";
    platforms = lib.platforms.linux;
  };
})
