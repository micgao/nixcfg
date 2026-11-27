// See docs/features.md#letta — "Reflection error swallowed"
//
// Logs the reflection error that classifyReflectionConfigurationError() discards.
// Diagnostic, not a cure. debugLog is hoisted at top level (letta.js:4214), so it is
// in scope here. Lines are an array because a template literal in this position needs
// escaped backticks and ${}, which is how the first draft of this file broke.
import { readFileSync, writeFileSync } from "node:fs";

const [bundlePath] = process.argv.slice(2);
const bundle = readFileSync(bundlePath, "utf8");

const from = [
  "function recordReflectionConfigurationFailure(params) {",
  "  const configurationError = classifyReflectionConfigurationError(params.error);",
  "  if (!configurationError)",
  "    return false;",
].join("\n");

const marker = "PATCHED-BY-NIXCFG: reflection-error-logged";
const to = [
  "function recordReflectionConfigurationFailure(params) {",
  "  const configurationError = classifyReflectionConfigurationError(params.error);",
  "  if (!configurationError) {",
  "    /* " + marker + " */",
  '    debugLog("memory", `Reflection error unclassified (agent ${params.agentId}, model ${params.model ?? "unset"}): ${params.error ?? "the worker reported no error string"}`);',
  "    return false;",
  "  }",
].join("\n");

const count = bundle.split(from).length - 1;
if (count !== 1) {
  if (bundle.includes(marker)) {
    console.error("patch-reflection-error: already applied to this bundle, cannot happen on a clean build");
  } else {
    console.error(`patch-reflection-error: expected 1 match, found ${count} — upstream moved the classifier call site. Check whether it logs the unclassified error now; if so, drop this patch.`);
  }
  process.exit(1);
}

writeFileSync(bundlePath, bundle.replace(from, () => to));
