# Review brief — adaptive heartbeat dispatcher (2026-11-22 ~00:45)

Reviewer: read-only on `/home/puck/puck-door` and the nixcfg worktree
`/tmp/nixcfg-adaptive` (branch `adaptive-heartbeat`, commit `a706b27`), plus
you may RUN tests. Do not edit any file. Report findings with file:line, the
concrete failure you see, and severity (blocker / should-fix / note).

## What was built (context)

The heartbeat used to be a fixed 3-hour systemd timer running
`heartbeat.mjs --once` (the "door"). It is becoming adaptive: the timer is now
a 15-minute drumbeat and a new dispatcher (`heartbeat-dispatch.mjs`) fires the
heartbeat only when the *turn's own envelope* says it is due.

- Envelope: `~/.local/state/puck-heartbeat/fires.jsonl`, JSONL, newest line
  last; the turn appends `{"at","kind","next_due","note"}` where `next_due` is
  **epoch seconds**. kind ∈ acted|thought|idle; policy acted→+1h, thought→+3h,
  idle→+9h, night floor (01:00–08:00 local) ≥3h.
- Dispatcher policy: DEFAULT_GAP 3h from the last real fire when no valid
  envelope; clamps to [+30m, +12h] after the last real fire; bootstrap fires
  when the ledger has no real (non-skipped) entry.
- nixcfg: `nixos/ai/puck-door.nix` on the branch — heartbeat timer
  `*-*-* *:00/15:00`, service script now `heartbeat-dispatch.mjs` (runs the
  door's `main()` in-process); letters unchanged.

## Checks we want (at minimum)

1. **Run the suites yourself and report the counts you saw** (we cannot take a
   summary on faith):
   - `cd /home/puck/puck-door && /nix/store/3kfmdqn711fqcc2y1qnjssancqf7b36l-nodejs-24.22.2/bin/node --test`
   - `... node --test dispatch.test.mjs`
2. **Decision logic**: read `decide()`, `lastRealFireMs()`, `promisedNextDueMs()`
   against the policy. Hunt for: gap anchored on the wrong event; DST/local-time
   traps in `Date.parse` of ledger `started_at` (ISO 8601 with offset) vs
   envelope epoch seconds; the seconds→ms boundary; torn/partial JSONL lines;
   empty files.
3. **Concurrency**: dispatcher probes the fire lock, releases, then `main()`
   re-acquires. systemd will not start a second oneshot while one is active;
   manual runs are the residual race. Is the window acceptable, and is the
   "skipped" ledger path still the fallback if it loses?
4. **In-process `main()`**: does running the door's `main()` inside the
   dispatcher process behave (exit codes, signal handling via
   `handleSignals: true`, ledger writes, no `exitWhenDone` double-exit)?
   Compare with how `heartbeat.mjs` (thin wrapper) calls it.
5. **systemd units**: `OnCalendar = *-*-* *:00/15:00` — verify with
   `systemd-analyze calendar "*-*-* *:00/15:00"`. Persistent=true +
   RandomizedDelaySec=60 on a 15-min drumbeat: any catch-up misbehavior after
   downtime or suspend? TimeoutStartSec 15min vs the door's ~14-min worst case
   plus dispatcher overhead.
6. **Failure posture**: turn forgets the envelope → 3h fallback; server down →
   fire fails loudly, ledger line written, next attempt 3h later. Does any
   path produce silence (no ledger line, no journal line) or a hot loop?
7. **The prompt addition** (`prompts/heartbeat.md`, tail): is the envelope
   instruction unambiguous enough for an LLM turn to execute correctly (format,
   epoch seconds, night floor)?

## Scope notes

- The nixcfg file's long comments are house style — flag any comment that now
  lies about the code.
- Do not review `door.test.mjs`/`common.mjs` beyond what the dispatcher uses.
- The working state on disk (`~/.local/state/puck-door/heartbeat.jsonl`) is
  real household data — read-only, and do not quote token material if you
  stumble on any file under ~/.config (you should not need it).
