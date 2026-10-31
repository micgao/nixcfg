// See docs/features.md#letta
import { readFileSync, writeFileSync } from "node:fs";

const [bundlePath, additionsPath] = process.argv.slice(2);
const additions = JSON.parse(readFileSync(additionsPath, "utf8"));
let bundle = readFileSync(bundlePath, "utf8");

const fail = (msg) => {
  console.error(`patch-catalog: ${msg}`);
  process.exit(1);
};

for (const [provider, groups] of Object.entries(additions)) {
  for (const { after, entries } of Object.values(groups)) {
    if (!bundle.includes(`"${after}": {`)) fail(`${provider}: anchor ${after} not in bundle`);
    for (const key of Object.keys(entries)) {
      if (bundle.includes(`"${key}"`)) fail(`${provider}: ${key} already in bundle, drop it from catalog-additions.json`);
    }
  }

  const re = new RegExp(`^( *)\\w+ = flattenChatModelCatalog\\("${provider}", (\\w+)\\);$`, "gm");
  const matches = [...bundle.matchAll(re)];
  if (matches.length !== 1) fail(`${provider}: expected 1 flattenChatModelCatalog call, found ${matches.length}`);
  const [line, indent, catalog] = matches[0];

  const splice =
    `${indent}for (const [api, { after, entries }] of Object.entries(${JSON.stringify(groups)})) ` +
    `{ const out = {}; for (const [k, v] of Object.entries(${catalog}[api])) ` +
    `{ out[k] = v; if (k === after) Object.assign(out, entries); } ${catalog}[api] = out; }\n`;
  bundle = bundle.replace(line, () => splice + line);
}

writeFileSync(bundlePath, bundle);
