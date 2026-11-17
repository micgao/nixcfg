// Keeps the model's reasoning private: it never becomes a chat line, live or
// replayed. The reasoning still reaches the model itself; only the view stops.
//
// Guarding the render call sites alone is not enough: a ternary patched from
// `cond ? <Reasoning/> : next` to `false ? <Reasoning/> : next` still renders
// the branch, because `false` only changes which arm is chosen, not whether
// the expression runs. So the lines are dropped where they are created and
// where they are committed. The transcript mapper in the same module already
// returns null for reasoning (upstream), so it is left alone.
import { readFileSync, writeFileSync } from "node:fs";

const [bundlePath] = process.argv.slice(2);
let bundle = readFileSync(bundlePath, "utf8");

const edits = [
  // 1. Line buffer: a streamed reasoning chunk never creates a line. The delta
  //    still counts toward the token readout.
  //    The anchor is the id lookup and its guard, not the top of the case:
  //    0.34.53 added handleOtidTransition between the lookup and the create,
  //    which broke an anchor that named the case head. The leftover after the
  //    splice is that call plus the create, which the hidden case reuses.
  [
    "streamed chunks",
    `      const id = resolveReasoningLineId(b3, chunkWithIds);
      if (!id) {
        break;
      }`,
    `      if (typeof chunk2.reasoning === "string")
        b3.tokenCount += Buffer.byteLength(chunk2.reasoning, "utf8");
      break;
    }
    case "reasoning_hidden": {
      const chunkWithIds = chunk2;
      const id = resolveReasoningLineId(b3, chunkWithIds);
      if (!id) {
        break;
      }`,
  ],
  // 2. History replay: a stored reasoning message becomes no line at all.
  [
    "history replay",
    `      case "reasoning_message": {
        const exists2 = buffers.byId.has(lineId);
        buffers.byId.set(lineId, {
          kind: "reasoning",
          id: lineId,
          text: trimFinishedReasoningText(msg.reasoning ?? ""),
          phase: "finished",
          messageId: msg.id
        });
        if (!exists2)
          buffers.order.push(lineId);
        break;
      }`,
    `      case "reasoning_message": {
        break;
      }`,
  ],
  // 3. Commit loop: a reasoning line that gets in another way still never
  //    reaches the rendered transcript.
  [
    "commit filter",
    `      if ("phase" in ln && ln.phase === "finished") {
        if (shouldSkipCommittedToolCall(ln)) {`,
    `      if (ln.kind === "reasoning")
        continue;
      if ("phase" in ln && ln.phase === "finished") {
        if (shouldSkipCommittedToolCall(ln)) {`,
  ],
];

for (const [name, from, to] of edits) {
  if (bundle.includes(to)) {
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
