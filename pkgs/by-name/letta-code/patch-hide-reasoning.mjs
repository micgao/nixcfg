// Keeps the model's reasoning private:
//   1. it is not written to the transcript on disk, and
//   2. it is not drawn in the chat view (live or replayed).
// The reasoning still reaches the model itself; only the local copies stop.
import { readFileSync, writeFileSync } from "node:fs";

const [bundlePath] = process.argv.slice(2);
let bundle = readFileSync(bundlePath, "utf8");

// 1. Transcript: turn a reasoning line into "no record" instead of a saved one.
const transcriptFrom = `    case "reasoning":
      return {
        kind: "reasoning",
        text: line.text,
        captured_at: capturedAt,
        source_line_id: line.id,
        source_message_id: line.messageId
      };`;
const transcriptTo = `    case "reasoning":
      return null;`;

// 2. Live view (the turn in progress).
const liveFrom = `ln.kind === "reasoning" ? /* @__PURE__ */ jsx_dev_runtime100.jsxDEV(LiveReas`;
const liveTo = `false ? /* @__PURE__ */ jsx_dev_runtime100.jsxDEV(LiveReas`;

// 3. Replayed conversation (history loaded from disk).
const historyFrom = `item.kind === "reasoning" ? /* @__PURE__ */ jsx_dev_runtime99.jsxDEV(ReasoningMessage, {`;
const historyTo = `false ? /* @__PURE__ */ jsx_dev_runtime99.jsxDEV(ReasoningMessage, {`;

const edits = [
  ["transcript", transcriptFrom, transcriptTo],
  ["live", liveFrom, liveTo],
  ["history", historyFrom, historyTo],
];

const transcriptDone = `source_message_id: line.messageId
      };
    case "reasoning":
      return null;`;

const alreadyApplied = (name, to) =>
  name === "transcript" ? bundle.includes(transcriptDone) : bundle.includes(to);

for (const [name, from, to] of edits) {
  if (alreadyApplied(name, to)) {
    console.error(`patch-hide-reasoning: ${name} already applied; drop that edit`);
    process.exit(1);
  }
  const count = bundle.split(from).length - 1;
  if (count !== 1) {
    console.error(`patch-hide-reasoning: ${name} expected 1 match, found ${count}`);
    process.exit(1);
  }
  bundle = bundle.replace(from, () => to);
}

writeFileSync(bundlePath, bundle);
