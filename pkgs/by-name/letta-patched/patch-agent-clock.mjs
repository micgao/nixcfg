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
