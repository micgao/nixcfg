{
  lib,
  stdenv,
  stdenvNoCC,
  fetchurl,
  patchelf,
  buildPackages,
}:

let
  version = "1.12.0";
  build = "202612251826";
  nodeVersion = "v26.15.1";
  esbuildVersion = "0.28.2";
  piEnvVersion = "1.12.0-build.202612251826";

  piRoamFile = "pi-roam-202612251826.tar.gz";
  piRoamHash = "sha256-tpoNGNhXdlMx3YtADPGiAruUoZi/QPevSfEzmAGEbQk=";

  nodeFile = "node-v26.15.1-esbuild-0.28.2-linux-x64-atomic-5d56a4356945d72d0279f4c3";
  nodeHash = "sha256-XVakNWlF1y0CefTDY5EDo5PdfRl1C92wAzI54ppUyL8=";

  # The command-line install ships a pi-env daemon for every system,
  # because a Pi Roam server deploys them to the SSH hosts it uses.
  piEnvHashes = {
    android-arm64 = "sha256-HrPrO2cL89fPDwxhM3wKG+EExUnX41/h1LerIPVjBss=";
    android-x64 = "sha256-djDdfHC9Y7HuJQ5Yay+vylcvi/eFNXxeCgNlzQGqx2c=";
    darwin-arm64 = "sha256-xmEfaZWLWrLnkOvoZ/EwCY3jdB0E0diHrleFDi2TQKA=";
    darwin-x64 = "sha256-7mswMVicTgsiQDIP+Cn6NRKAgyRNke6kdwpyoDjg8r4=";
    linux-arm64 = "sha256-Ztg/MOm8rnnYmyHHAd/Mx/7WOhh0Ph7hkNALVY/5hrc=";
    linux-x64 = "sha256-UJDtl3qz8ZBIpnVF7awYi1dK8/dNPi0D7uAsHkX6lx0=";
    windows-arm64 = "sha256-qwwybp4ZrjQgi+wtTBtCkQIAJSaAWBI2fjJ9PzTIku4=";
    windows-x64 = "sha256-MJe84sqo2bDtFbiPA+O5YIW8fl76k2yvpuN9u9jhps0=";
  };

  dlBase = "https://dl.earendil.com/pi-roam/stable/files";

  piRoamSrc = fetchurl {
    url = "${dlBase}/${piRoamFile}";
    hash = piRoamHash;
  };

  nodeSrc = fetchurl {
    url = "${dlBase}/${nodeFile}.tar.gz";
    hash = nodeHash;
  };

  piEnvSrcs = lib.mapAttrs (
    system: hash:
    fetchurl {
      url = "${dlBase}/pi-env-${piEnvVersion}-${system}.tar.gz";
      inherit hash;
    }
  ) piEnvHashes;
in
stdenvNoCC.mkDerivation (finalAttrs: {
  pname = "pi-roam";
  inherit version;

  src = piRoamSrc;

  # The release pieces are already built and bundled by upstream; this only
  # unpacks them into the command-line install's layout.
  dontUnpack = true;
  dontConfigure = true;
  dontBuild = true;
  dontStrip = true;

  nativeBuildInputs = [ patchelf ];

  installPhase = "${lib.getExe buildPackages.python3} ${./install.py}";

  doInstallCheck = stdenvNoCC.buildPlatform.canExecute stdenvNoCC.hostPlatform;
  installCheckPhase = "${lib.getExe buildPackages.python3} ${./install.py} --check";

  env = {
    PI_ROAM_BUILD = build;
    PI_ROAM_VERSION = version;
    PI_ROAM_NODE_VERSION = nodeVersion;
    PI_ROAM_ESBUILD_VERSION = esbuildVersion;
    PI_ROAM_PI_ENV_VERSION = piEnvVersion;
    PI_ROAM_SRC = "${piRoamSrc}";
    PI_ROAM_NODE_SRC = "${nodeSrc}";
    PI_ROAM_NODE_NAME = lib.removeSuffix ".tar.gz" nodeFile;
    PI_ROAM_PI_ENV_SRCS = builtins.toJSON (lib.mapAttrs (_: drv: "${drv}") piEnvSrcs);
    PI_ROAM_NODE_INTERPRETER = stdenv.cc.bintools.dynamicLinker;
    PI_ROAM_NODE_RPATH = lib.makeLibraryPath [ (lib.getLib stdenv.cc.cc) ];
  };

  passthru.updateScript = ./update.nu;

  meta = {
    description = "One Pi per person: the Pi Roam server, its command and the API plugins import";
    homepage = "https://github.com/earendil-works/pi/tree/main/apps/roam";
    license = lib.licenses.mit;
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
    platforms = [ "x86_64-linux" ];
    mainProgram = "pi-roam";
  };
})
