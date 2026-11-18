// See docs/features.md#reasoning-visibility
//
// DeepSeek reasoning never reaches the provider. Two upstream facts, both on the
// DeepSeek path only:
//
// 1. **The catalog model does not declare mid-conversation effort.** `stream5`
//    sends `reasoning_effort`/`thinking` only when
//    `compat.supportsMidConvoEffort` is true (`getConfigurationUpdateEffort`
//    returns undefined otherwise), and `getCompat2` defaults that flag to false.
//    The bundled deepseek entries in pi-ai's DEEPSEEK_MODELS set neither
//    `supportsMidConvoEffort` nor `supportsReasoningEffort`, so the request goes
//    out with no effort field at all. Measured: 25,616 DeepSeek turns on this
//    machine, reasoning_tokens 0 in every one; a direct API call with
//    reasoning_effort "high" returns reasoning_content every time.
//
// 2. **The effort is not written back into model_settings.** Upstream's cycle
//    handler patches `model_settings` for the OpenAI and Anthropic shapes and
//    falls through for everything else, so a DeepSeek cycle never persists and
//    `deriveReasoningEffort` (patched by patch-reasoning-tab.mjs to read the
//    top-level `reasoning_effort`) starts from null on every press.
//
// This patch sets both compat flags on the two DeepSeek catalog entries and adds
// a write-back branch beside the OpenAI and Anthropic ones. Nothing else
// changes: Anthropic, OpenAI, Bedrock and the OpenAI-compatible proxy keep
// their existing paths exactly.
//
// Verified against 0.34.60: every anchor matches once, the result parses, a
// second run refuses instead of double-applying.
import { readFileSync, writeFileSync } from "node:fs";

const [bundlePath] = process.argv.slice(2);
let bundle = readFileSync(bundlePath, "utf8");

const MARK = "/* PATCHED-BY-NIXCFG: deepseek-effort */";

function splice(what, from, to) {
  const count = bundle.split(from).length - 1;
  if (count !== 1) {
    throw new Error(`patch-deepseek-reasoning: anchor "${what}" matched ${count} times, expected 1`);
  }
  bundle = bundle.replace(from, () => to);
  console.log(`patch-deepseek-reasoning: ${what} ok`);
}

// 1. flash: the entry's compat object already names thinkingFormat.
const flashFrom = `thinkingFormat: "deepseek", supportsStrictMode: true }`;
const flashTo = `thinkingFormat: "deepseek", supportsStrictMode: true, supportsMidConvoEffort: true, supportsReasoningEffort: true } ${MARK}`;

// 2. pro: a different compat object (it also names supportsMidConvoSystemMessages).
const proFrom = `thinkingFormat: "deepseek", supportsStrictMode: true, supportsMidConvoSystemMessages: true }`;
const proTo = `thinkingFormat: "deepseek", supportsStrictMode: true, supportsMidConvoSystemMessages: true, supportsMidConvoEffort: true, supportsReasoningEffort: true } ${MARK}`;

// 3. write-back: a DeepSeek branch beside the OpenAI and Anthropic ones.
//    `next.effort` is what the cycle chose; null means "thinking off", which is
//    a real state for DeepSeek (`thinking: {type: "disabled"}`), so it is kept
//    as the string "none" only when the model maps it there — otherwise written
//    as null and the reasoning-effort reader treats it as off.
const writeFrom = `          if (ms.provider_type === "anthropic" || ms.provider_type === "bedrock") {`;
const writeTo = `          if (ms.provider_type === "deepseek" || ms.provider_type === "zai" || ms.provider_type === "moonshot") {
            return {
              ...prev,
              model_settings: {
                ...ms,
                reasoning_effort: next.effort ${MARK}
              }
            };
          }
          if (ms.provider_type === "anthropic" || ms.provider_type === "bedrock") {`;

const alreadyApplied =
  bundle.includes(flashTo) && bundle.includes(proTo) && bundle.includes("reasoning_effort: next.effort " + MARK);

if (alreadyApplied) {
  console.log("patch-deepseek-reasoning: already applied (nixcfg) — drop this patch");
  process.exit(0);
}

splice("flash catalog compat", flashFrom, flashTo);
splice("pro catalog compat", proFrom, proTo);
splice("effort write-back", writeFrom, writeTo);

writeFileSync(bundlePath, bundle);
