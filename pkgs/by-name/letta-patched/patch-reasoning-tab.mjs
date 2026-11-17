// See docs/features.md#reasoning-visibility
//
// Two faults behind one dead key.
//
// 1. **The key is gated.** Ctrl+T cycles the reasoning tier only when
//    `reasoningTabCycleEnabled` is true, and the upstream default is false
//    (DEFAULT_SETTINGS, and `App3({ ... reasoningTabCycleEnabled = false })`
//    behind it, which feeds `onCycleReasoningEffort` — undefined kills the key
//    silently). The gate is a misnomer: it governs the only control over whether
//    reasoning shows at all.
//
// 2. **The cycle only knows Anthropic and OpenAI shapes.** `deriveReasoningEffort`
//    reads `model_settings.reasoning.reasoning_effort` for `openai` and
//    `model_settings.effort` for `anthropic`/`bedrock`, then falls back to the
//    `llm_config` field `reasoning_effort` — which `buildModelSettings` writes
//    only when the backend has a local model catalog. On this local backend the
//    cycle writes an effort, nothing reads it back, and the next press starts
//    over from the same place. DeepSeek's settings carry a top-level
//    `reasoning_effort` string (`provider_type: "deepseek"`), which no branch
//    looks at. That is why a live key would still have cycled nothing here.
//
// Fix for 2, narrowly: when `model_settings` declares a `provider_type` that is
// not one of the four shapes above and carries a top-level `reasoning_effort`
// string, read that. Anthropic, OpenAI, Bedrock and OpenAI-compatible (no
// provider_type) keep their existing paths exactly.
//
// Verified against the 0.34.60 bundle: both new anchors match once, the result
// parses, a second run refuses instead of double-applying.
import { readFileSync, writeFileSync } from "node:fs";

const [bundlePath] = process.argv.slice(2);
let bundle = readFileSync(bundlePath, "utf8");

const MARK = "/* PATCHED-BY-NIXCFG: reasoning */";

function splice(what, from, to) {
  const count = bundle.split(from).length - 1;
  if (count !== 1) {
    throw new Error(`patch-reasoning-tab: anchor "${what}" matched ${count} times, expected 1`);
  }
  bundle = bundle.replace(from, () => to);
  console.log(`patch-reasoning-tab: ${what} ok`);
}

const defaultFrom = `    reasoningTabCycleEnabled: false,`;
const defaultTo = `    reasoningTabCycleEnabled: true, ${MARK}`;

const deriveFrom = `  if (modelSettings && "provider_type" in modelSettings) {
    const providerType = modelSettings.provider_type;
    if ((providerType === "openai"`;
const deriveTo = `  if (modelSettings && "provider_type" in modelSettings) {
    const providerType = modelSettings.provider_type;
    {
      const plainEffort = modelSettings.reasoning_effort; ${MARK}
      if ((providerType === "deepseek" || providerType === "zai" || providerType === "moonshot") &&
          (plainEffort === null || plainEffort === "none" || plainEffort === "minimal" ||
           plainEffort === "low" || plainEffort === "medium" || plainEffort === "high" ||
           plainEffort === "xhigh" || plainEffort === "max"))
        return plainEffort;
    }
    if ((providerType === "openai"`;

const usageFrom = 'USAGE2 = "Usage: /reasoning-tab [on|off|status] (default is off)"';
const usageTo = 'USAGE2 = "Usage: /reasoning-tab [on|off|status] (default is on here)"';

const alreadyApplied =
  bundle.includes(defaultTo) && bundle.includes("const plainEffort = modelSettings.reasoning_effort;") && bundle.includes(usageTo);

if (alreadyApplied) {
  console.log("patch-reasoning-tab: already applied (nixcfg) — drop this patch");
  process.exit(0);
}

splice("default settings", defaultFrom, defaultTo);
splice("effort derivation", deriveFrom, deriveTo);
splice("usage text", usageFrom, usageTo);

writeFileSync(bundlePath, bundle);
