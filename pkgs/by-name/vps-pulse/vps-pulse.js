#!/usr/bin/env node
/**
 * vps-pulse — zero-dependency Node CLI that snapshots this box into JSONL.
 *
 * Faithful rebuild (by Skye, 2 Dec 2026) from the standout trial candidate's
 * own description of the tool it built on 1 Dec 2026. That original was NOT
 * recovered — a live check on the VPS on 2 Dec found no /home/micgao/work/,
 * no pulse files and no timer — so this is a clean-room recreation from the
 * spec, not the candidate's code:
 *   - snapshots load, memory, disk, failed units, process table and
 *     listening sockets into JSONL
 *   - renders deltas against the previous reading
 *   - scheduled on a 15-minute systemd user timer and on each heartbeat
 *   - process names come from /proc/PID/cmdline, because /proc/PID/stat's
 *     comm reports "MainThread" for every Letta server process here
 *
 * Usage:
 *   node vps-pulse.js [--out pulse.jsonl] [--print]
 *   VPS_PULSE_OUT=/path/to/pulse.jsonl node vps-pulse.js
 *
 * The previous snapshot is kept in <out>.last.json next to the JSONL file
 * so deltas can be computed. Nothing else is written.
 */
'use strict';

const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const { execFileSync } = require('node:child_process');

function readFileSafe(p) {
  try { return fs.readFileSync(p, 'utf8'); } catch { return null; }
}

function parseArgs(argv) {
  const opts = { out: process.env.VPS_PULSE_OUT || 'pulse.jsonl', print: false };
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--out' && argv[i + 1]) opts.out = argv[++i];
    else if (argv[i] === '--print') opts.print = true;
    else if (argv[i] === '--help' || argv[i] === '-h') {
      console.log('Usage: node vps-pulse.js [--out pulse.jsonl] [--print]');
      process.exit(0);
    }
  }
  return opts;
}

function loadAvg() {
  const raw = readFileSafe('/proc/loadavg');
  if (!raw) return { load1: os.loadavg()[0], load5: os.loadavg()[1], load15: os.loadavg()[2] };
  const [load1, load5, load15] = raw.trim().split(/\s+/).map(Number);
  return { load1, load5, load15 };
}

function memory() {
  const raw = readFileSafe('/proc/meminfo');
  const mem = {};
  if (raw) {
    for (const line of raw.split('\n')) {
      const m = line.match(/^(\w+):\s+(\d+)\s+kB/);
      if (m) mem[m[1]] = Number(m[2]) * 1024;
    }
  }
  return {
    total: mem.MemTotal ?? os.totalmem(),
    available: mem.MemAvailable ?? os.freemem(),
    free: mem.MemFree ?? null,
    swapTotal: mem.SwapTotal ?? null,
    swapFree: mem.SwapFree ?? null,
  };
}

function disk() {
  const out = {};
  for (const mount of ['/', os.homedir()]) {
    try {
      const s = fs.statfsSync(mount);
      out[mount] = {
        total: s.blocks * s.bsize,
        available: s.bavail * s.bsize,
        free: s.bfree * s.bsize,
      };
    } catch { /* mount may not exist */ }
  }
  return out;
}

function failedUnits(scopeArgs) {
  try {
    const raw = execFileSync(
      'systemctl', [...scopeArgs, '--failed', '--no-legend', '--plain'],
      { encoding: 'utf8', timeout: 5000 },
    ).trim();
    if (!raw) return [];
    return raw.split('\n').map((line) => line.trim().split(/\s+/)[0]).filter(Boolean);
  } catch { return []; }
}

function processTable() {
  const procs = [];
  let entries = [];
  try { entries = fs.readdirSync('/proc'); } catch { return procs; }
  for (const name of entries) {
    if (!/^\d+$/.test(name)) continue;
    const pid = Number(name);
    const statRaw = readFileSafe(`/proc/${pid}/stat`);
    const cmdRaw = readFileSafe(`/proc/${pid}/cmdline`);
    const statusRaw = readFileSafe(`/proc/${pid}/status`);
    if (!statRaw) continue;
    // comm is in parens and may contain spaces; stat fields after it are stable.
    const closeParen = statRaw.lastIndexOf(')');
    const after = statRaw.slice(closeParen + 2).split(' ');
    const comm = statRaw.slice(statRaw.indexOf('(') + 1, closeParen);
    // The candidate's MainThread fix: name from cmdline, comm only as fallback.
    const argv = cmdRaw ? cmdRaw.split('\0').filter(Boolean) : [];
    const cmdName = argv.length ? path.basename(argv[0]) : null;
    const rssMatch = statusRaw ? statusRaw.match(/^VmRSS:\s+(\d+)\s+kB/m) : null;
    procs.push({
      pid,
      name: cmdName || comm,
      state: after[0] || null,
      ppid: Number(after[1]) || null,
      rssBytes: rssMatch ? Number(rssMatch[1]) * 1024 : null,
      cmdline: argv.join(' ').slice(0, 200) || null,
    });
  }
  procs.sort((a, b) => a.pid - b.pid);
  return procs;
}

function listeningSockets() {
  // Prefer ss when present; fall back to /proc/net/tcp{,6} state 0A (LISTEN).
  try {
    const raw = execFileSync('ss', ['-ltn', '-H'], { encoding: 'utf8', timeout: 5000 });
    return raw.trim().split('\n').filter(Boolean).map((line) => {
      const parts = line.trim().split(/\s+/);
      return { proto: 'tcp', local: parts[3] || null, state: parts[0] || null };
    });
  } catch { /* fall through */ }
  const out = [];
  for (const file of ['/proc/net/tcp', '/proc/net/tcp6']) {
    const raw = readFileSafe(file);
    if (!raw) continue;
    for (const line of raw.split('\n').slice(1)) {
      const f = line.trim().split(/\s+/);
      if (f[3] !== '0A' || !f[1]) continue;
      const [ipHex, portHex] = f[1].split(':');
      out.push({ proto: 'tcp', local: `${ipHex}:${parseInt(portHex, 16)}`, state: 'LISTEN' });
    }
  }
  return out;
}

function snapshot() {
  const mem = memory();
  const diskInfo = disk();
  return {
    ts: new Date().toISOString(),
    hostname: os.hostname(),
    load: loadAvg(),
    memory: { ...mem, used: mem.total != null && mem.available != null ? mem.total - mem.available : null },
    disk: diskInfo,
    failedUnits: {
      system: failedUnits([]),
      user: failedUnits(['--user']),
    },
    processes: processTable(),
    listening: listeningSockets(),
  };
}

function deltas(prev, cur) {
  if (!prev) return null;
  const prevPids = new Set((prev.processes || []).map((p) => p.pid));
  const curPids = new Set(cur.processes.map((p) => p.pid));
  const failedPrev = [...(prev.failedUnits?.system || []), ...(prev.failedUnits?.user || [])];
  const failedCur = [...cur.failedUnits.system, ...cur.failedUnits.user];
  return {
    load1: +(cur.load.load1 - (prev.load?.load1 ?? 0)).toFixed(3),
    memAvailableBytes: cur.memory.available - (prev.memory?.available ?? 0),
    diskAvailableBytes: Object.fromEntries(
      Object.keys(cur.disk).map((m) => [m, cur.disk[m].available - (prev.disk?.[m]?.available ?? 0)]),
    ),
    failedUnitsAdded: failedCur.filter((u) => !failedPrev.includes(u)),
    failedUnitsCleared: failedPrev.filter((u) => !failedCur.includes(u)),
    processCount: cur.processes.length - (prev.processes?.length ?? 0),
    newPids: [...curPids].filter((p) => !prevPids.has(p)).slice(0, 20),
    endedPids: [...prevPids].filter((p) => !curPids.has(p)).slice(0, 20),
    listeningCount: cur.listening.length - (prev.listening?.length ?? 0),
  };
}

function main() {
  const opts = parseArgs(process.argv.slice(2));
  const outPath = path.resolve(opts.out);
  const lastPath = `${outPath}.last.json`;
  const prev = (() => {
    try { return JSON.parse(fs.readFileSync(lastPath, 'utf8')); } catch { return null; }
  })();
  const cur = snapshot();
  cur.delta = deltas(prev, cur);
  fs.mkdirSync(path.dirname(outPath), { recursive: true });
  fs.appendFileSync(outPath, `${JSON.stringify(cur)}\n`);
  fs.writeFileSync(lastPath, `${JSON.stringify(cur)}\n`);
  if (opts.print) console.log(JSON.stringify(cur, null, 2));
  else console.log(`pulse ${cur.ts} processes=${cur.processes.length} failed=${cur.failedUnits.system.length + cur.failedUnits.user.length} listening=${cur.listening.length} -> ${outPath}`);
}

main();
