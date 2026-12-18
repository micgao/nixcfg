{
  lib,
  stdenvNoCC,
  makeWrapper,
  nodejs,
}:

stdenvNoCC.mkDerivation {
  pname = "vps-pulse";
  version = "1.0";

  src = ./vps-pulse.js;
  dontUnpack = true;

  nativeBuildInputs = [ makeWrapper ];

  installPhase = ''
    runHook preInstall
    install -Dm644 $src $out/lib/vps-pulse/vps-pulse.js
    makeWrapper ${lib.getExe nodejs} $out/bin/vps-pulse \
      --add-flags $out/lib/vps-pulse/vps-pulse.js
    runHook postInstall
  '';

  meta = {
    description = "Snapshot a box's load, memory, disk, failed units, processes and listening sockets into JSONL";
    mainProgram = "vps-pulse";
    platforms = lib.platforms.linux;
  };
}
