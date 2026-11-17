// See docs/features.md#letta — "The clock that never moved"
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
import { readFileSync, writeFileSync } from "node:fs";

const [bundlePath] = process.argv.slice(2);
let bundle = readFileSync(bundlePath, "utf8");

const from = `  projectAgent(record2) {
    const defaultConversation = this.findConversation("default", record2.id);
    const messageIds = defaultConversation?.in_context_message_ids ?? [];
    const inContextMessageIds = defaultConversation?.in_context_message_ids ?? messageIds;
    const lastRunCompletion = defaultConversation?.last_message_at ?? defaultConversation?.updated_at ?? null;
    return projectLocalAgentState(this.projectableAgentRecord(record2), messageIds, inContextMessageIds, lastRunCompletion);
  }`;

const toMarked = `  projectAgent(record2) {
    /* PATCHED-BY-NIXCFG: live projection */
    const liveConversation = (() => {
      let best, bestDate = "";
      for (const conversation of this.conversations.values()) {
        if (conversation.id === "default" || conversation.agent_id !== record2.id) continue;
        const date = conversation.last_message_at ?? conversation.updated_at ?? "";
        if (date > bestDate) { bestDate = date; best = conversation; }
      }
      return best;
    })();
    const messageIds = [];
    const inContextMessageIds = liveConversation?.in_context_message_ids ?? [];
    const lastRunCompletion = liveConversation?.last_message_at ?? liveConversation?.updated_at ?? null;
    return projectLocalAgentState(this.projectableAgentRecord(record2), messageIds, inContextMessageIds, lastRunCompletion);
  }`;

if (bundle.includes(toMarked)) {
  console.error("patch-agent-clock: already applied (nixcfg) — drop this patch");
  process.exit(1);
}

const count = bundle.split(from).length - 1;
if (count !== 1) {
  console.error(`patch-agent-clock: expected 1 match of projectAgent, found ${count}`);
  process.exit(1);
}

bundle = bundle.replace(from, () => toMarked);
writeFileSync(bundlePath, bundle);
