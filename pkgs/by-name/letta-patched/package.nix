# See docs/features.md#letta
{
  inputs,
  stdenv,
  nodejs,
}:
inputs.llm-agents.packages.${stdenv.hostPlatform.system}.letta-code.overrideAttrs (old: {
  postFixup = (old.postFixup or "") + ''
    ${nodejs}/bin/node ${./patch-catalog.mjs} \
      $out/lib/node_modules/@letta-ai/letta-code/letta.js \
      ${./catalog-additions.json}
    ${nodejs}/bin/node ${./patch-core-memory.mjs} \
      $out/lib/node_modules/@letta-ai/letta-code/letta.js
    ${nodejs}/bin/node ${./patch-agent-clock.mjs} \
      $out/lib/node_modules/@letta-ai/letta-code/letta.js
    ${nodejs}/bin/node ${./patch-reasoning-tab.mjs} \
      $out/lib/node_modules/@letta-ai/letta-code/letta.js
    ${nodejs}/bin/node ${./patch-deepseek-reasoning.mjs} \
      $out/lib/node_modules/@letta-ai/letta-code/letta.js
  '';
})
