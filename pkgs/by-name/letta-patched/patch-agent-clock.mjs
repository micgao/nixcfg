//
// `projectAgent()` projects an agent's state from the conversation literally
// named `default` for that agent. Puck's `default` conversation ran from
// 2026-10-27 to 2026-11-05, was compacted 18 times, and has not been written to
// since. Every fresh conversation therefore opens with a two-and-a-half-week-old
// "Last message" line, and the projected `message_ids` / `in_context_message_ids`
// point into a fossil's innermost thirty messages.
//
// Fix, both halves in one place:
//   - `message_ids` stays empty. It is only read on the `default` resume path,
//     and a non-empty list from another conversation would be a lie.
//   - `in_context_message_ids` and the last-run clock come from the agent's
//     most recently updated real conversation. Nothing live left there means
//     empty/undefined, which is the honest answer, not a stale date.
//
// `last_message_at` and `updated_at` are plain strings on the stored record, so
// the comparison is a lexicographic sort on ISO-8601, which matches
// `listLocalConversations`'s own ordering.
//
// 2026-12-03: the minifier renumbers the parameter each bump (record2 in
// 0.34.75, record6 in 0.34.79), so the anchor now captures the parameter name
// with a regex instead of hard-coding it. The body shape after the signature
// is the invariant.
import { readFileSync, writeFileSync } from "node:fs";

const [bundlePath] = process.argv.slice(2);
let bundle = readFileSync(bundlePath, "utf8");

const marker = "PATCHED-BY-NIXCFG: live projection";

if (bundle.includes(marker)) {
  console.error("patch-agent-clock: already applied (nixcfg) — drop this patch");
  process.exit(1);
}

const pattern =
  /^( {2}projectAgent\((record\d+)\) \{\n    const defaultConversation = this\.findConversation\("default", \2\.id\);\n    const messageIds = defaultConversation\?\.in_context_message_ids \?\? \[\];\n    const inContextMessageIds = defaultConversation\?\.in_context_message_ids \?\? messageIds;\n    const lastRunCompletion = defaultConversation\?\.last_message_at \?\? defaultConversation\?\.updated_at \?\? null;\n    return projectLocalAgentState\(this\.projectableAgentRecord\(\2\), messageIds, inContextMessageIds, lastRunCompletion\);\n  \})/m;

const match = bundle.match(pattern);
if (!match) {
  console.error(
    "patch-agent-clock: no projectAgent(recordN) with the expected body — upstream reshaped it; read the new body before re-anchoring",
  );
  process.exit(1);
}

const [, original, recordVar] = match;

const replacement = `  projectAgent(${recordVar}) {
    /* ${marker} */
    const liveConversation = (() => {
      let best, bestDate = "";
      for (const conversation of this.conversations.values()) {
        if (conversation.id === "default" || conversation.agent_id !== ${recordVar}.id) continue;
        const date = conversation.last_message_at ?? conversation.updated_at ?? "";
        if (date > bestDate) { bestDate = date; best = conversation; }
      }
      return best;
    })();
    const messageIds = [];
    const inContextMessageIds = liveConversation?.in_context_message_ids ?? [];
    const lastRunCompletion = liveConversation?.last_message_at ?? liveConversation?.updated_at ?? null;
    return projectLocalAgentState(this.projectableAgentRecord(${recordVar}), messageIds, inContextMessageIds, lastRunCompletion);
  }`;

bundle = bundle.replace(original, () => replacement);

if (!bundle.includes(marker)) {
  console.error("patch-agent-clock: replacement did not land");
  process.exit(1);
}

writeFileSync(bundlePath, bundle);
