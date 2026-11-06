# See docs/features.md#deepseek-harness
{
  inputs,
  stdenv,
  lib,
  nodejs,
  pnpm,
}:
inputs.llm-agents.packages.${stdenv.hostPlatform.system}.dsh.overrideAttrs (old: {
  postFixup = (old.postFixup or "") + ''
    wrapProgram $out/bin/dsh \
      --prefix PATH : ${
        lib.makeBinPath [
          nodejs
          pnpm
        ]
      }
  '';
})
