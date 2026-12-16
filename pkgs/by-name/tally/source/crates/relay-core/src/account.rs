//! Terminal test observer: the completed account rendered from the ledger (design §2.5,
//! §6.2 step 8 "The test observer displays the completed account and can retrieve both
//! original bodies"). Read-only.
use crate::clock::fmt_time;
use crate::ids::short;
use crate::rows::{exchange, exchanges_where, grants_where, return_for_exchange, ExRow};
use chrono_tz::Tz;
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use std::fmt::Write;

/// Which original body to retrieve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Letter,
    Answer,
}

/// Exact bytes of an item's original letter or its recorded answer.
pub fn body_of(c: &Connection, item: &str, which: Which) -> Option<Vec<u8>> {
    let ex = exchange(c, item).ok()??;
    match which {
        Which::Letter => Some(ex.body),
        Which::Answer => return_for_exchange(c, &ex.id).ok()?.map(|r| r.body),
    }
}

/// Visible-whitespace rendering: `⇥` tab, `␍` carriage return, `¶` newline, `∎` end of bytes.
pub fn visible(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let mut out = String::new();
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push_str("¶\n");
        }
        out.push_str("   │");
        for ch in line.chars() {
            match ch {
                '\t' => out.push_str("⇥   "),
                '\r' => out.push('␍'),
                c => out.push(c),
            }
        }
    }
    out.push_str("∎\n");
    out
}

fn summarize(detail: &str) -> String {
    let Ok(Value::Object(m)) = serde_json::from_str::<Value>(detail) else { return detail.to_string() };
    let mut parts = Vec::new();
    for (k, v) in m.iter() {
        if k == "body_b64" || k == "permitted" || v.is_null() {
            continue;
        }
        let s = match v {
            Value::String(s) if k.ends_with("sha256") => short(s).to_string() + "…",
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        parts.push(format!("{k}={s}"));
    }
    parts.join(" ")
}

fn history(c: &Connection, tz: Tz, ex: &ExRow, out: &mut String) {
    let mut st = c
        .prepare("SELECT seq, at, kind, actor, detail FROM events WHERE exchange_id = ?1 ORDER BY seq")
        .expect("prepare");
    let rows = st
        .query_map([&ex.id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?))
        })
        .expect("query");
    for row in rows.flatten() {
        let (seq, at, kind, actor, detail) = row;
        let _ = writeln!(out, "   {}  #{:<5} {:<20} {:<10} {}", fmt_time(at, tz), seq, kind, actor, summarize(&detail));
    }
}

pub fn render(c: &Connection, tz: Tz) -> String {
    let mut out = String::new();
    let bar = "═".repeat(100);
    let meta = |k: &str| -> String {
        c.query_row("SELECT value FROM meta WHERE key = ?1", [k], |r| r.get::<_, String>(0))
            .optional()
            .ok()
            .flatten()
            .unwrap_or_default()
    };
    let generation: i64 = c.query_row("SELECT generation FROM writer_epoch WHERE id = 1", [], |r| r.get(0)).unwrap_or(0);
    let (min_seq, max_seq): (i64, i64) =
        c.query_row("SELECT min(seq), max(seq) FROM events", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap_or((0, 0));
    let _ = writeln!(out, "{bar}");
    let _ = writeln!(out, " RELAY · HOUSEHOLD ACCOUNT · terminal test observer");
    let _ = writeln!(out, "{bar}");
    let _ = writeln!(out, " ledger: {}", meta("ledger_kind"));
    let _ = writeln!(out, " writer generation {generation} · room sequence {min_seq}..{max_seq} · policy sha256 {}… · test charter sha256 {}…",
                     short(&meta("policy_sha256")), short(&meta("charter_sha256")));

    let items = exchanges_where(c, "1 = 1").unwrap_or_default();
    let _ = writeln!(out, "\n ITEMS ({})", items.len());
    for ex in &items {
        let ret = return_for_exchange(c, &ex.id).ok().flatten();
        let _ = writeln!(out, "  {}  {} → {}  · thread {} · {} depth {}{}",
                         ex.display, ex.author, ex.recipient.as_deref().unwrap_or("(unaddressed)"), ex.thread, ex.kind, ex.depth,
                         ex.parent_id.as_deref().and_then(|p| exchange(c, p).ok().flatten()).map(|p| format!(" · child of {}", p.display)).unwrap_or_default());
        let _ = writeln!(out, "         state {} · outcome {} · return {}{}",
                         ex.state, ex.outcome.as_deref().unwrap_or("—"), ex.return_disposition.as_deref().unwrap_or("—"),
                         ex.condition.as_deref().map(|c| format!(" · condition {c}")).unwrap_or_default());
        let _ = writeln!(out, "         letter {} B sha256 {}{}", ex.body.len(), ex.body_sha,
                         ret.as_ref().map(|r| format!("\n         answer {} B sha256 {}", r.body.len(), r.body_sha)).unwrap_or_default());
    }

    for ex in &items {
        let _ = writeln!(out, "\n ── {} history ─────────────────────────────────────────────", ex.display);
        history(c, tz, ex, &mut out);
        let _ = writeln!(out, "\n ── {} original letter · {} wrote ({} bytes, sha256 {}) ──", ex.display, ex.author, ex.body.len(), ex.body_sha);
        out.push_str(&visible(&ex.body));
        if let Some(r) = return_for_exchange(c, &ex.id).ok().flatten() {
            let who = ex.recipient.as_deref().unwrap_or("?");
            let _ = writeln!(out, " ── {} answer · outcome {} · {} wrote ({} bytes, sha256 {}) ──", ex.display, r.outcome, who, r.body.len(), r.body_sha);
            if let Some(n) = &r.relay_note {
                let _ = writeln!(out, "   Relay records (Relay's own words): {n}");
            }
            out.push_str(&visible(&r.body));
        }
    }

    let _ = writeln!(out, "\n GRANTS");
    for g in grants_where(c, "1 = 1").unwrap_or_default() {
        let item = g.exchange_id.as_deref().and_then(|e| exchange(c, e).ok().flatten()).map(|x| x.display).unwrap_or_else(|| "—".into());
        let _ = writeln!(out, "  {} {:<13} {:<10} item {:<7} gen {} runtime {:<16} entered {} received {} released {} ({})",
                         g.display, g.purpose.as_str(), g.resident, item, g.generation, g.runtime_id.as_deref().unwrap_or("—"),
                         g.entered_at.map(|t| fmt_time(t, tz)).unwrap_or_else(|| "—".into()),
                         g.received_at.map(|_| "✓").unwrap_or("—"),
                         g.released_at.map(|t| fmt_time(t, tz)).unwrap_or_else(|| "LIVE".into()),
                         g.release_reason.as_deref().unwrap_or("—"));
    }

    let _ = writeln!(out, "\n INCIDENTS");
    let mut st = c.prepare("SELECT display, door, kind, opened_at, closed_at, updates, notes FROM incidents ORDER BY display").expect("prepare");
    let rows: Vec<(String, String, String, i64, Option<i64>, i64, String)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))
        .expect("query")
        .flatten()
        .collect();
    if rows.is_empty() {
        let _ = writeln!(out, "  (none)");
    }
    for (d, door, kind, opened, closed, updates, notes) in rows {
        let _ = writeln!(out, "  {d} · {door} · {kind} · opened {} · {} · updates {updates}", fmt_time(opened, tz),
                         closed.map(|t| format!("closed {}", fmt_time(t, tz))).unwrap_or_else(|| "OPEN".into()));
        for l in notes.lines() {
            let _ = writeln!(out, "      {l}");
        }
    }

    let _ = writeln!(out, "\n PROCEDURAL REJECTIONS");
    let mut st = c.prepare("SELECT at, actor, detail FROM events WHERE kind = 'REJECTED' ORDER BY seq").expect("prepare");
    let rows: Vec<(i64, String, String)> =
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).expect("query").flatten().collect();
    if rows.is_empty() {
        let _ = writeln!(out, "  (none)");
    }
    for (at, actor, detail) in rows {
        let v: Value = serde_json::from_str(&detail).unwrap_or(Value::Null);
        let _ = writeln!(out, "  {} {:<10} {} → {}: {}", fmt_time(at, tz), actor, v["op"].as_str().unwrap_or("?"),
                         v["code"].as_str().unwrap_or("?"), v["detail"].as_str().unwrap_or(""));
    }
    out
}
