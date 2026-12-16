//! Earliest pending timer in the ledger, so a controllable test clock can jump straight to
//! the next moment at which Relay has something to do (design §6.1 item 5).
use crate::clock::HOUR;
use crate::policy::Policy;
use crate::proto::{compose_window_bounds, Ctx};
use crate::relay::RelayError;
use crate::rows::grants_where;
use rusqlite::{params, Connection};

fn q(c: &Connection, sql: &str, now: i64, out: &mut Vec<i64>) -> Result<(), RelayError> {
    let v: Option<i64> = c.query_row(sql, [now], |r| r.get(0))?;
    if let Some(v) = v {
        out.push(v);
    }
    Ok(())
}

pub fn next_timer(c: &Connection, p: &Policy, now: i64) -> Result<Option<i64>, RelayError> {
    let mut t: Vec<i64> = Vec::new();
    q(c, "SELECT min(next_eligible_at) FROM turns WHERE state = 'READY' AND next_eligible_at > ?1", now, &mut t)?;
    q(c, "SELECT min(expires_at) FROM turns WHERE state = 'READY' AND expires_at > ?1", now, &mut t)?;
    q(c, "SELECT min(timer_at) FROM exchanges WHERE state = 'WAIT_TIMER' AND timer_at > ?1", now, &mut t)?;
    q(c, "SELECT min(root_deadline) FROM exchanges WHERE state IN ('NEEDS_ADDRESS','QUEUED') AND root_deadline > ?1", now, &mut t)?;
    q(c, "SELECT min(deadline) FROM returns WHERE state IN ('RETURN_READY','RETURN_GRANTED') AND deadline > ?1 \
          AND source_exchange IN (SELECT id FROM exchanges WHERE parent_id IS NULL AND kind = 'REQUEST')", now, &mut t)?;
    let qd = p.queue_delay_ms();
    let v: Option<i64> = c.query_row(
        "SELECT min(ready_at) + ?2 FROM turns WHERE state = 'READY' AND ready_at + ?2 > ?1", params![now, qd], |r| r.get(0))?;
    t.extend(v);

    // Rate waits for residents whose head is otherwise eligible.
    for r in &p.residents {
        let ready: i64 = c.query_row(
            "SELECT count(*) FROM turns WHERE resident = ?1 AND state = 'READY' AND next_eligible_at <= ?2",
            params![r, now], |x| x.get(0))?;
        if ready == 0 {
            continue;
        }
        let last: Option<i64> = c.query_row("SELECT max(at) FROM starts WHERE resident = ?1", [r], |x| x.get(0))?;
        if let Some(l) = last {
            t.push(l + p.min_start_interval_ms());
        }
        let (cnt, oldest): (i64, Option<i64>) = c.query_row(
            "SELECT count(*), min(at) FROM starts WHERE resident = ?1 AND at > ?2",
            params![r, now - 24 * HOUR], |x| Ok((x.get(0)?, x.get(1)?)))?;
        if cnt >= p.autonomous_turns.maximum_starts_per_rolling_day as i64 {
            if let Some(o) = oldest {
                t.push(o + 24 * HOUR);
            }
        }
    }

    // Live grant deadlines (§3.7).
    for g in grants_where(c, "released_at IS NULL")? {
        match g.entered_at {
            None => {
                if let Some(pa) = g.presented_at {
                    t.push(pa + p.entry_deadline_ms());
                }
            }
            Some(e) => {
                if let Some(tr) = g.terminate_requested_at {
                    t.push(tr + p.termination_grace_ms());
                } else {
                    if g.received_at.is_none() {
                        t.push(e + p.receipt_deadline_ms());
                    }
                    t.push(g.last_heartbeat_at.unwrap_or(e) + p.missing_heartbeat_ms());
                    t.push(e + p.max_execution_ms());
                }
            }
        }
    }

    // Next composing window.
    let ctx = Ctx { policy: p, now, generation: 0, tz: p.tz() };
    for day in [0, 1] {
        for (_, start, _) in compose_window_bounds(&ctx, day) {
            t.push(start);
        }
    }
    Ok(t.into_iter().filter(|x| *x > now).min())
}
