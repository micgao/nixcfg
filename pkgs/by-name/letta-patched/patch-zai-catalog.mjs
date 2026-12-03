// Add GLM-5.4 to the embedded zai provider catalog in letta.js.
//
// The runtime resolves BYOK models through its own embedded catalog inside
// letta.js, not through the pi-ai data files shipped alongside it: in
// 0.34.75 the pi-ai `providers/data/zai.json` already carries glm-5.4, but
// the bundle's embedded zai table does not, so `zai/glm-5.4` fails at turn
// resolution with `Unknown model "glm-5.4" for provider "zai"` (verified
// 2026-12-03, headless run against the vps-beauharnois fake environment).
//
// Entry mirrors the embedded `chat:glm-5.3` zai entry exactly, per
// docs.z.ai/guides/llm/glm-5.4 and docs.z.ai/guides/overview/pricing.md
// (fetched 2026-12-03): 1M context, 128K output (131072), reasoning with
// `reasoning_effort: max` supported, pricing identical to glm-5.3
// ($1.4 in / $0.26 cached / $4.4 out). Input is declared text-only — the
// model does accept images, but the embedded 5.3 (non-flash) entry is
// text-only and no inputLimits block is copied, so vision stays out of
// scope until someone verifies image handling end to end.
//
// The `zai-coding-cn` table (China mirror) is deliberately left alone; the
// household provider type is `zai`.
import { readFileSync, writeFileSync } from "node:fs";

const [bundlePath] = process.argv.slice(2);
let bundle = readFileSync(bundlePath, "utf8");

// Anchor: the full head of the zai provider's `chat:glm-5.3` entry. The
// baseUrl (api.z.ai, not open.bigmodel.cn) is what separates it from the
// zai-coding-cn copy, and the provider field separates it from the
// opencode / opencode-go copies of the same id.
const anchor =
  '"chat:glm-5.3": { id: "glm-5.3", name: "GLM-5.3", api: "openai-completions", provider: "zai", baseUrl: "https://api.z.ai/api/coding/paas/v4",';
const entry =
  '"chat:glm-5.4": { id: "glm-5.4", name: "GLM-5.4", api: "openai-completions", provider: "zai", baseUrl: "https://api.z.ai/api/coding/paas/v4", reasoning: true, input: ["text"], cost: { input: 1.4, output: 4.4, cacheRead: 0.26, cacheWrite: 0 }, contextWindow: 1e6, maxTokens: 131072, thinkingLevelMap: { off: null, minimal: null, low: "low", medium: null, high: "high", xhigh: null, max: "max" }, compat: { supportsStore: false, supportsReasoningEffort: true, maxTokensField: "max_tokens", thinkingFormat: "zai", supportsStrictMode: true, zaiToolStream: true }, type: "chat" }, ';

// Idempotency check runs BEFORE the anchor check: the anchor still matches
// after the entry is inserted (the entry is placed before it), so an
// anchor-first guard would double-insert on a re-run.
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

// Assert the entry landed in the zai table (provider field must read zai).
const zaiEntry = bundle.indexOf(
  '"chat:glm-5.4": { id: "glm-5.4", name: "GLM-5.4", api: "openai-completions", provider: "zai"',
);
if (zaiEntry === -1) {
  console.error("patch-zai-catalog: insertion did not land");
  process.exit(1);
}

writeFileSync(bundlePath, bundle);
console.log("patch-zai-catalog: glm-5.4 added to the embedded zai catalog");
