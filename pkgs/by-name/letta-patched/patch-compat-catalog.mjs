// Give openai-compatible BYOK providers real model metadata.
//
// Upstream (src/backend/dev/pi-openai-compatible-provider.ts) discovers
// models from `{base_url}/models`. 0.34.117 parses some endpoint fields
// (served context length, reasoning), but bare IDs still land on
// LOCAL_ENDPOINT_DEFAULT_CONTEXT_WINDOW (128000), reasoning: false, and no
// thinkingLevelMap — so a pinned reasoning_effort is never sent and context
// windows clamp to 128k on every new conversation. Verified against letta
// 0.34.75 during the 2026-11-30 settings-flap investigation (Slork journal
// 2026-11-30-heartbeat-timer.md); anchors refreshed for 0.34.117.
//
// Four edits:
//  1. trust endpoint-reported contextLength instead of clamping to 128k;
//  2. let buildModel pass metadata.thinkingLevelMap through to the model;
//  3. openAICompatibleDiscover consults a house hint table (regex →
//     metadata), letting endpoint-reported fields override the hint;
//  4. widen the discovery timeout (2s is tight under shared-quota latency).
//
// getSupportedThinkingLevels then advertises real levels for compat models,
// so /model and `model set --reasoning` work the same as on built-in
// providers.
import { readFileSync, writeFileSync } from "node:fs";

const [bundlePath] = process.argv.slice(2);
let bundle = readFileSync(bundlePath, "utf8");

function replaceOnce(label, from, to) {
  const count = bundle.split(from).length - 1;
  if (count !== 1) {
    if (bundle.includes(to)) {
      console.error(`patch-compat-catalog: ${label}: already applied, check anchor`);
    } else {
      console.error(`patch-compat-catalog: ${label}: expected 1 match, found ${count}`);
    }
    process.exit(1);
  }
  bundle = bundle.replace(from, () => to);
}

// 1. context-length trust (unique, count verified against 0.34.117)
replaceOnce(
  "clamp",
  "const contextWindow = servedContextLength !== undefined ? servedContextLength : Math.min(contextLength ?? LOCAL_ENDPOINT_DEFAULT_CONTEXT_WINDOW, LOCAL_ENDPOINT_DEFAULT_CONTEXT_WINDOW);",
  "const contextWindow = servedContextLength !== undefined ? servedContextLength : contextLength ?? LOCAL_ENDPOINT_DEFAULT_CONTEXT_WINDOW;",
);

// 2. thinkingLevelMap passthrough in buildModel's return
replaceOnce(
  "levelmap",
  "reasoning: metadata.thinking === true,",
  "reasoning: metadata.thinking === true,\n      ...(metadata.thinkingLevelMap ? { thinkingLevelMap: metadata.thinkingLevelMap } : {}),",
);

// 3. hint table for openai-compatible discovery. Mirror the built-in
// catalog entry for each model (levels exactly as the vendor's map defines
// them — qwen3.8-flash genuinely has no "high": off/minimal/high/max are
// null upstream, so only low/medium/xhigh are advertised). Whole-function
// replacement: the map line alone also exists in another local provider.
const discover = [
  "var openAICompatibleDiscover = async (context3) => {",
  "  const list = await context3.fetchJson(`${context3.openAIBaseURL}/models`);",
  "  return parseOpenAICompatibleModels(list).map(context3.buildModel);",
  "};",
].join("\n");
const discovered = [
  "function openAICompatibleHint(modelId) {",
  "  const table = [",
  '    { re: /^qwen3\\.8-flash$/, meta: { contextLength: 1e6, maxTokens: 131072, thinking: true, compat: { supportsReasoningEffort: true, thinkingFormat: "qwen" }, thinkingLevelMap: { off: null, minimal: null, low: "low", medium: "medium", high: null, xhigh: "xhigh", max: null } } },',
  "  ];",
  "  const hit = table.find((entry) => entry.re.test(modelId));",
  "  return hit ? { id: modelId, ...hit.meta } : { id: modelId };",
  "}",
  "var openAICompatibleDiscover = async (context3) => {",
  "  const list = await context3.fetchJson(`${context3.openAIBaseURL}/models`);",
  "  return parseOpenAICompatibleModels(list).map((metadata) => context3.buildModel({ ...openAICompatibleHint(metadata.id), ...metadata }));",
  "};",
].join("\n");
replaceOnce("discover-hint", discover, discovered);

// 4. discovery timeout 2s -> 5s (shared-quota endpoints answer slowly).
replaceOnce(
  "timeout",
  "LOCAL_ENDPOINT_DISCOVERY_TIMEOUT_MS = 2000",
  "LOCAL_ENDPOINT_DISCOVERY_TIMEOUT_MS = 5000",
);

writeFileSync(bundlePath, bundle);
