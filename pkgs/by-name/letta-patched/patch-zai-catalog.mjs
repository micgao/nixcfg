import { readFileSync, writeFileSync } from "node:fs";

const [bundlePath] = process.argv.slice(2);
let bundle = readFileSync(bundlePath, "utf8");

const anchor =
  '"chat:glm-5.3": { id: "glm-5.3", name: "GLM-5.3", api: "openai-completions", provider: "zai", baseUrl: "https://api.z.ai/api/coding/paas/v4",';
const entry =
  '"chat:glm-5.4": { id: "glm-5.4", name: "GLM-5.4", api: "openai-completions", provider: "zai", baseUrl: "https://api.z.ai/api/coding/paas/v4", reasoning: true, input: ["text"], cost: { input: 1.4, output: 4.4, cacheRead: 0.26, cacheWrite: 0 }, contextWindow: 1e6, maxTokens: 131072, thinkingLevelMap: { off: null, minimal: null, low: "low", medium: null, high: "high", xhigh: null, max: "max" }, compat: { supportsStore: false, supportsReasoningEffort: true, maxTokensField: "max_tokens", thinkingFormat: "zai", supportsStrictMode: true, zaiToolStream: true }, type: "chat" }, ';

if (bundle.includes(entry)) {
  console.error("patch-zai-catalog: already applied, check anchor");
  process.exit(0);
}

const anchorCount = bundle.split(anchor).length - 1;
if (anchorCount !== 1) {
  console.error(
    `patch-zai-catalog: expected 1 match for the zai glm-5.3 anchor, found ${anchorCount}`,
  );
  process.exit(1);
}

bundle = bundle.replace(anchor, () => entry + anchor);

const zaiEntry = bundle.indexOf(
  '"chat:glm-5.4": { id: "glm-5.4", name: "GLM-5.4", api: "openai-completions", provider: "zai"',
);
if (zaiEntry === -1) {
  console.error("patch-zai-catalog: insertion did not land");
  process.exit(1);
}

writeFileSync(bundlePath, bundle);
console.log("patch-zai-catalog: glm-5.4 added to the embedded zai catalog");
