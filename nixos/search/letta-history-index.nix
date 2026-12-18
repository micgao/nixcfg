{
  inputs,
  lib,
  pkgs,
  ...
}:
let
  qmd = inputs.llm-agents.packages.${pkgs.stdenv.hostPlatform.system}.qmd;

  qmd-history-refresh = pkgs.writeShellScriptBin "qmd-history-refresh" ''
    export PATH=${
      lib.makeBinPath [
        pkgs.python3
        pkgs.letta-patched
        qmd
        pkgs.coreutils
        pkgs.gnused
      ]
    }:"$PATH"
    exec ${pkgs.bash}/bin/bash ${./payload}/refresh.sh "$@"
  '';
in
{
  environment.systemPackages = [
    qmd
    qmd-history-refresh
  ];
}
