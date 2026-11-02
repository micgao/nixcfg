# See docs/features.md#t3-code
{
  inputs,
  stdenvNoCC,
  runtimeShell,
  coreutils,
}:
let
  t3code = inputs.llm-agents.packages.${stdenvNoCC.hostPlatform.system}.t3code;
in
stdenvNoCC.mkDerivation {
  pname = "t3code";
  inherit (t3code) version;

  dontUnpack = true;

  installPhase = ''
    runHook preInstall

    mkdir -p $out/bin $out/share
    ln -s ${t3code}/share/* $out/share/

    runtime=$out/share/t3code-runtime
    mkdir -p $runtime
    ln -s $out/bin/t3 $runtime/t3
    echo ${t3code.version} > $runtime/.install-complete

    substitute ${./t3.sh} $out/bin/t3 \
      --subst-var-by shell ${runtimeShell} \
      --subst-var-by coreutils ${coreutils} \
      --subst-var-by version ${t3code.version} \
      --subst-var-by runtime $runtime \
      --subst-var-by t3 ${t3code}/bin/t3
    chmod +x $out/bin/t3

    runHook postInstall
  '';

  passthru.upstream = t3code;
  meta = t3code.meta // {
    mainProgram = "t3";
  };
}
