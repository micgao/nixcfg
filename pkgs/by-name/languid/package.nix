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
  revision = "595d94736af6667e07851955d07e2a0b69e646a6";
  sourceHash = "79192828c864b7efc4a5d6a6a8eec48f1c5419ea33d94b8c531ba16ecdce2f3f";
in
stdenvNoCC.mkDerivation (finalAttrs: {
  pname = "languid";
  version = "1.9.1";

  src = fetchurl {
    url = "https://tangled.org/cameron.stream/languid/archive/${revision}.tar.gz";
    sha256 = sourceHash;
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
    hash = "sha256-qpvuQ+eHvhwA0Bm69Z7UuIqUAhqihL5vdhS8p32PPTw=";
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
    license = lib.licenses.agpl3Only;
    mainProgram = "languid";
    platforms = lib.platforms.linux;
  };
})
