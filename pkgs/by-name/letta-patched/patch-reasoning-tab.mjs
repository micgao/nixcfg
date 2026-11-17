// See docs/features.md#letta — "The Tab key that cycles nothing"
//
// Ctrl+T is bound to "cycle reasoning tier", but cycling is gated on
// `reasoningTabCycleEnabled`, a settings flag whose default is **false**
// (DEFAULT_SETTINGS in the bundle, and `App3({ ... reasoningTabCycleEnabled =
// false })` behind it, which feeds `onCycleReasoningEffort` — undefined kills
// the key silently).
//
// The flag is meant to be opt-in through `/reasoning-tab on`, which the help
// text describes as "the Tab shortcut for reasoning tiers". What it actually
// governs, since the reasoning-hiding patch was dropped, is the *only* control
// over reasoning display on this engine: with the key unbound there is no way
// to turn reasoning on or off, and nothing in the UI says why. The upstream
// default assumes Tab is needed for something else; on a DeepSeek conversation
// Tab does nothing else in the composer, so the gate protects nothing and takes
// the toggle away.
//
// Two edits, both on the same literal:
//   1. `DEFAULT_SETTINGS.reasoningTabCycleEnabled: false` → `true`, so a fresh
//      settings file starts with the key live.
//   2. The help text keeps saying "default is off" only if that stays true;
//      it does not, so say what the default is.
//
// Existing settings files are not rewritten. `~/.letta/settings.json` already
// says `true` on this machine; the default only matters when the file is new or
// the key is missing.
import { readFileSync, writeFileSync } from "node:fs";

const [bundlePath] = process.argv.slice(2);
let bundle = readFileSync(bundlePath, "utf8");
const before = bundle;

function splice(what, from, to) {
  const count = bundle.split(from).length - 1;
  if (count !== 1) {
    throw new Error(`patch-reasoning-tab: anchor "${what}" matched ${count} times, expected 1`);
  }
  bundle = bundle.replace(from, () => to);
  console.log(`patch-reasoning-tab: ${what} ok`);
}

if (bundle.includes("reasoningTabCycleEnabled: true,\n") &&
    bundle.includes("(default is on here)")) {
  console.log("patch-reasoning-tab: already applied (nixcfg) — drop this patch");
  process.exit(0);
}

splice(
  "default settings",
  "    tokenStreaming: false,\n    reasoningTabCycleEnabled: false,",
  "    tokenStreaming: false,\n    reasoningTabCycleEnabled: true,"
);

splice(
  "usage text",
  'USAGE2 = "Usage: /reasoning-tab [on|off|status] (default is off)"',
  'USAGE2 = "Usage: /reasoning-tab [on|off|status] (default is on here)"'
);

if (bundle === before) {
  throw new Error("patch-reasoning-tab: no change made");
}
writeFileSync(bundlePath, bundle);
