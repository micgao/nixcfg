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

replaceOnce(
  "clamp",
  "const contextWindow = servedContextLength !== undefined ? servedContextLength : Math.min(contextLength ?? LOCAL_ENDPOINT_DEFAULT_CONTEXT_WINDOW, LOCAL_ENDPOINT_DEFAULT_CONTEXT_WINDOW);",
  "const contextWindow = servedContextLength !== undefined ? servedContextLength : contextLength ?? LOCAL_ENDPOINT_DEFAULT_CONTEXT_WINDOW;",
);

replaceOnce(
  "levelmap",
  "reasoning: metadata.thinking === true,",
  "reasoning: metadata.thinking === true,\n      ...(metadata.thinkingLevelMap ? { thinkingLevelMap: metadata.thinkingLevelMap } : {}),",
);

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

replaceOnce(
  "timeout",
  "LOCAL_ENDPOINT_DISCOVERY_TIMEOUT_MS = 2000",
  "LOCAL_ENDPOINT_DISCOVERY_TIMEOUT_MS = 5000",
);

writeFileSync(bundlePath, bundle);
