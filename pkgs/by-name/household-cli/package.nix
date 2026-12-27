{
  lib,
  stdenv,
  makeWrapper,
  letta-patched,
}:
stdenv.mkDerivation {
  name = "household-letta";

  src = ./.;

  nativeBuildInputs = [ makeWrapper ];

  dontConfigure = true;
  dontBuild = true;

  installPhase = ''
    runHook preInstall
    mkdir -p $out/bin
    makeWrapper ${lib.getExe letta-patched} $out/bin/household-letta \
      --set HOME /persist/letta-household
    runHook postInstall
  '';
}
