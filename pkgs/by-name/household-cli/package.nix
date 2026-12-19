# See docs/glue-law.md
{
  lib,
  stdenv,
  bash,
  makeWrapper,
  letta-patched,
}:
stdenv.mkDerivation {
  name = "household-letta";

  src = ./.;

  nativeBuildInputs = [ makeWrapper ];
  buildInputs = [ bash ];

  dontConfigure = true;
  dontBuild = true;

  installPhase = ''
    runHook preInstall
    mkdir -p $out/bin
    install -Dm755 household-letta.sh $out/bin/household-letta
    patchShebangs $out/bin/household-letta
    # --set-default: baked defaults, still overridable from the environment —
    # which is what the tests use to intercept the exec.
    wrapProgram $out/bin/household-letta \
      --set-default HOUSEHOLD_CLI_LETTA ${lib.getExe letta-patched} \
      --set-default HOUSEHOLD_CLI_HOME /persist/letta-household
    runHook postInstall
  '';

  passthru.tests = stdenv.mkDerivation {
    name = "household-cli-tests";
    src = ./.;
    nativeBuildInputs = [ bash ];
    dontConfigure = true;
    dontBuild = true;
    installPhase = ''
      runHook preInstall
      mkdir -p $out/bin
      install -Dm755 test_household-cli.sh $out/bin/test_household-cli
      patchShebangs $out/bin/test_household-cli
      runHook postInstall
    '';
  };
}
