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

// 3. **The tier list comes back empty on this backend.** `getReasoningTierOptionsForHandle`
//    drops every catalog entry whose `updateArgs.context_window` differs from the window it
//    was handed. The catalog (taken from the provider's own limits) says 1,000,000 for
//    deepseek-flash; the agent's `context_window_limit` here is 200,000, which is what the
//    cycle passes in. All four tiers (none/low/high/max) are filtered out, `tiers.length < 2`
//    returns silently, and nothing is ever shown or saved. Measured 2026-11-18: the handler
//    never writes `model_settings`, so the turn sends `thinking: {type:"disabled"}` and
//    usage.reasoning stays 0.
//
//    Fix: if the window the caller holds matches no catalog entry at all, treat it as
//    unknown and fall through to the function's own "no window given" path. When it does
//    match an entry, the filter behaves exactly as before.
const tierCtxFrom = `  const effectiveContextWindow = contextWindow ?? (() => {`;
const tierCtxTo = `  const effectiveContextWindow = (contextWindow !== undefined && !models2.some((m) => m.handle === catalogHandle && m.updateArgs?.context_window === contextWindow) ? undefined : contextWindow) ${MARK} ?? (() => {`;

// 4. **A mislabelled provider empties the list again.** `buildModelSettings(handle, …)` —
//    which every `ctx.conversation.updateLlmConfig` call goes through, including the
//    `/model-profile` mod's switch — stamps `provider_type: "openai"` on a DeepSeek model.
//    `resolveReasoningCycleTierLookupHandle` then builds `openai/deepseek-flash`, a handle
//    that exists nowhere in the catalog, and the tier list is empty for a second reason.
//    Measured 2026-11-18 by switching the profile and reading the record back:
//    `{"provider_type":"openai",…,"reasoning":{"reasoning_effort":"high"}}` → tiers `[]`.
//    The wire still worked (the openai branch reads `reasoning.reasoning_effort`), so this
//    only costs the cycle — but it is the drift the profile mod exists to prevent.
//
//    Fix, narrow: if the provider-derived handle yields no tiers and differs from the handle
//    the cycle was given, retry with the given handle.
const lookupScopeFrom = `  const options = params.openAICompatibleProxy`;
const lookupScopeTo = `  let options = params.openAICompatibleProxy`;
const lookupFallbackFrom = `  return options.map((option2) => ({
    id: option2.modelId,`;
const lookupFallbackTo = `  if (options.length === 0 && params.tierLookupHandle !== params.modelHandle) {
    options = getReasoningTierOptionsForHandle(params.modelHandle, params.contextWindow, params.reasoningCapabilities); ${MARK}
  }
  return options.map((option2) => ({
    id: option2.modelId,`;

const alreadyApplied =
  bundle.includes(defaultTo) && bundle.includes("const plainEffort = modelSettings.reasoning_effort;") && bundle.includes(usageTo);

if (alreadyApplied) {
  console.log("patch-reasoning-tab: already applied (nixcfg) — drop this patch");
  process.exit(0);
}

splice("default settings", defaultFrom, defaultTo);
splice("effort derivation", deriveFrom, deriveTo);
splice("usage text", usageFrom, usageTo);
splice("tier context window", tierCtxFrom, tierCtxTo);
splice("tier lookup scope", lookupScopeFrom, lookupScopeTo);
splice("tier lookup fallback", lookupFallbackFrom, lookupFallbackTo);

writeFileSync(bundlePath, bundle);
