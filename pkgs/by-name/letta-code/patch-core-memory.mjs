// See docs/features.md#core-memory-dollar-patterns
import { readFileSync, writeFileSync } from "node:fs";

const [bundlePath] = process.argv.slice(2);
let bundle = readFileSync(bundlePath, "utf8");

const from = "prompt.replaceAll(CORE_MEMORY_VARIABLE, coreMemory)";
const to = "prompt.replaceAll(CORE_MEMORY_VARIABLE, () => coreMemory)";

const count = bundle.split(from).length - 1;
if (count !== 1) {
  if (bundle.includes(to)) {
    console.error("patch-core-memory: already fixed upstream, drop this patch");
  } else {
    console.error(`patch-core-memory: expected 1 match, found ${count}`);
  }
  process.exit(1);
}

writeFileSync(bundlePath, bundle.replace(from, () => to));
